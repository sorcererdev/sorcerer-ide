//! Blocks that a person takes out are away: they stay in the document, follow their files, and an undo brings them
//! back (section 4 of the design "Comfortable to edit in").

mod support;

use std::ops::Range;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::undo::Undone;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockState, DocumentEvent, DocumentsRefusal, GroupNumber, InGroup, Place,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::{Author, LastChange, NodeLine, Refusal};
use support::document_core::{
    AGENT, Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, block_numbers, file, is_a_root, numbers,
};
use support::{A_PATH, VERSION_A, after_edits, one_above_the_other, places_of, told};

/// A second file, for what is typed elsewhere.
const NOTES: &str = "notes.txt";

/// What `space w` writes where nothing is left to save.
const NO_FILE: [&str; 0] = [];

// Out and back

#[test]
fn a_block_taken_out_comes_back_between_its_neighbors() {
    let core = Core::with_at_and_now();
    core.disk.write(NOTES, "one\n");
    core.add(NOTES, "file");
    let before = core.shows();
    assert_eq!(core.order(), [1, 2, 3]);

    core.take_out(2);
    assert_eq!(core.order(), [1, 3]);
    for _ in 0..2 {
        assert_turned(&core.undo(), &[2], &[]);
        assert_eq!(core.shows(), before);
        assert_turned(&core.redo(), &[], &[]);
        assert_eq!(core.order(), [1, 3]);
    }

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    core.undo();
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

#[test]
fn what_was_typed_around_a_block_taken_out_is_undone_in_order() {
    let core = Core::with_at_and_now();
    let mut seen = vec![(core.text(A_PATH), core.shows())];
    let mut then = |act: &dyn Fn()| {
        act();
        seen.push((core.text(A_PATH), core.shows()));
    };
    then(&|| core.type_in(2, 51..51, "("));
    then(&|| core.take_out(2));
    then(&|| core.type_in(1, 0..0, "    // Why.\n"));

    for _ in 0..2 {
        for before in seen.iter().rev().skip(1) {
            core.undo();
            assert_eq!(&(core.text(A_PATH), core.shows()), before);
        }
        for after in seen.iter().skip(1) {
            core.redo();
            assert_eq!(&(core.text(A_PATH), core.shows()), after);
        }
    }
}

#[test]
fn the_last_block_goes_out_and_comes_back() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_NOW);
    let before = core.shows();

    core.take_out(1);
    assert!(core.blocks().is_empty());
    assert_turned(&core.undo(), &[1], &[]);

    assert_eq!(core.shows(), before);
}

// All of them at once

/// The blocks of `at` and `now`, with an unsaved `(` in `now`, and below them all of [`NOTES`], whose path comes first.
fn with_three_blocks_of_two_files() -> Core {
    let core = Core::with_at_and_now();
    core.disk.write(NOTES, "one\n");
    core.add(NOTES, "file");
    core.type_in(2, 51..51, "(");
    told(&core.documents);
    core
}

/// It is one step: one list is told each way, and one undo is enough.
#[test]
fn all_blocks_go_at_once_and_come_back_in_their_order() {
    let core = with_three_blocks_of_two_files();
    let before = core.shows();
    let text = core.text(A_PATH);

    core.take_all_out();
    assert!(core.blocks().is_empty());
    assert_eq!(core.text(A_PATH), text);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = &told(&core.documents)[..] else {
        panic!("one list is told");
    };
    assert!(order.is_empty() && blocks.is_empty());

    for _ in 0..2 {
        assert_turned(&core.undo(), &[1, 2, 3], &[]);
        assert_eq!(core.shows(), before);
        assert!(matches!(
            &told(&core.documents)[..],
            [DocumentEvent::BlocksChanged { order, .. }] if *order == block_numbers(&[1, 2, 3])
        ));
        assert_turned(&core.redo(), &[], &[]);
        assert!(core.blocks().is_empty());
        told(&core.documents);
    }
}

#[test]
fn the_edits_of_all_blocks_taken_out_are_saved() {
    let core = with_three_blocks_of_two_files();
    core.type_in(3, 0..0, "no ");
    core.take_all_out();

    assert_eq!(core.space_w(), [A_PATH, NOTES]);

    assert_eq!(core.disk.read(A_PATH).unwrap(), core.text(A_PATH));
    assert_eq!(core.disk.read(NOTES).unwrap(), "no one\n");
}

/// The undo before it is still there to be redone.
#[test]
fn taking_all_out_of_an_empty_document_is_no_step() {
    let core = Core::with_at_and_now();
    core.take_out(1);
    core.take_all_out();
    told(&core.documents);

    core.take_all_out();

    assert_eq!(told(&core.documents), []);
    assert_turned(&core.undo(), &[2], &[]);
    assert_turned(&core.undo(), &[1], &[]);
    assert_eq!(core.order(), [1, 2]);
}

#[test]
fn an_agent_may_change_a_file_while_all_blocks_are_out() {
    let core = Core::with_at_and_now();
    let now = core.block(2).text;
    core.take_all_out();
    core.agent_types(A_PATH, 0..0, "// Above.\n");
    core.settle(A_PATH);

    assert_turned(&core.undo(), &[1, 2], &[]);

    assert_eq!(core.block(2).text, now);
    assert!(core.text(A_PATH).starts_with("// Above.\n"));
}

/// A lost block has nothing to show, so it stays away and is named, as after `space x`. The others come.
#[test]
fn a_lost_block_goes_with_the_others_and_stays_away() {
    let core = Core::with_at_and_now();
    core.disk.write(NOTES, "one\n");
    core.add(NOTES, "file");
    core.agent_replaces(A_PATH, IMPL_CLOCK, "struct Other;");
    core.settle(A_PATH);
    assert_eq!(core.block(2).state, BlockState::Lost);

    core.take_all_out();
    assert!(core.blocks().is_empty());

    assert_turned(&core.undo(), &[1, 3], &[2]);
}

/// What was typed is seen again before it is undone.
#[test]
fn an_emptied_block_comes_back_empty_and_then_has_its_text() {
    let core = Core::with_at_and_now();
    let before = core.shows();
    core.empty(2);
    core.settle(A_PATH);
    core.take_out(2);

    assert_turned(&core.undo(), &[2], &[]);
    assert_eq!(core.block(2).text, "");
    core.undo();

    assert_eq!(core.shows(), before);
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// `later` is typed below `now` and has no block of its own yet when that of `now` goes. It comes back with it, and
/// is divided off then.
#[test]
fn what_was_typed_in_a_block_comes_back_with_it_though_it_is_a_node_by_then() {
    let core = Core::with_at_and_now();
    core.type_in(2, 58..58, "\n    fn later(&self) {}\n");
    core.take_out(2);
    core.settle(A_PATH);

    core.undo();
    assert_eq!(core.order(), [1, 2, 3]);
    assert_eq!(core.block(3).text, "    fn later(&self) {}\n");

    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
}

#[test]
fn typing_after_a_block_was_taken_out_is_another_undo() {
    let core = Core::with_at_and_now();
    let typed = core.try_to_type(&core.block(1), 0..0, "x", InGroup::New);
    core.take_out(2);

    let on = InGroup::Numbered(typed.unwrap());
    let refused = core.try_to_type(&core.block(1), 1..1, "y", on);
    let taken_out = InGroup::Numbered(GroupNumber(2));
    let refused_too = core.try_to_type(&core.block(1), 1..1, "y", taken_out);
    let another = core.try_to_type(&core.block(1), 1..1, "y", InGroup::New);

    let closed = |group| {
        Err(DocumentsRefusal::GroupClosed {
            group: GroupNumber(group),
        })
    };
    assert_eq!(refused, closed(1));
    assert_eq!(refused_too, closed(2));
    assert_eq!(another, Ok(GroupNumber(3)));
}

#[test]
fn taking_a_block_out_forgets_what_was_undone() {
    let core = Core::with_at_and_now();
    core.type_in(1, 0..0, "x");
    core.undo();

    core.take_out(2);

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
}

#[test]
fn an_away_block_is_typed_in_by_nobody_and_is_not_taken_out_twice() {
    let core = Core::with_at_and_now();
    let now = core.block(2);
    core.take_out(2);

    let no_such_block = DocumentsRefusal::NoSuchBlock {
        block: BlockNumber(2),
    };
    let typed = core.try_to_type(&now, 0..0, "x", InGroup::New);
    assert_eq!(typed, Err(no_such_block.clone()));
    assert_eq!(core.try_to_take_out(2), Err(no_such_block));
}

// An agent between the two

#[test]
fn a_block_comes_back_as_an_agent_has_made_it() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    let longer = "fn now(&self) -> SystemTime {\n        // By an agent.\n        self.time\n    }";
    core.agent_replaces(A_PATH, FN_NOW, longer);
    core.agent_replaces(A_PATH, FN_AT, "pub fn at() {}");

    assert_turned(&core.undo(), &[2], &[]);

    assert_eq!(core.block(2).text, format!("    {longer}\n"));
    assert_eq!(core.block(2).state, BlockState::Shown);
}

#[test]
fn a_block_that_an_agent_emptied_stays_away() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    core.agent_types(A_PATH, 986..1043, "");
    core.settle(A_PATH);

    assert_turned(&core.undo(), &[], &[2]);
    assert_eq!(core.order(), [1]);
    for _ in 0..2 {
        assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
        assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
    }
}

#[test]
fn a_block_whose_file_was_renamed_stays_away() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    core.rename(A_PATH, "src/moved.rs");

    assert_turned(&core.undo(), &[], &[2]);

    assert_eq!(core.order(), [1]);
}

/// Another program takes the file away and puts it back. The block is found again, though nobody sees it.
#[test]
fn a_block_whose_file_went_and_came_back_comes_back() {
    let core = Core::with_at_and_now();
    let before = core.shows();
    core.take_out(2);
    core.rename(A_PATH, "src/moved.rs");
    core.rename("src/moved.rs", A_PATH);

    assert_turned(&core.undo(), &[2], &[]);

    assert_eq!(core.shows(), before);
}

/// Three functions of which the first two touch.
const THREE: &str = "fn a() {}\nfn b() {}\n\nfn c() {}\n";

#[test]
fn two_blocks_that_touch_have_each_its_own_text_when_they_come_back() {
    let core = Core::over(A_PATH, THREE);
    let (a, b) = (core.add(A_PATH, "fn a() {}"), core.add(A_PATH, "fn b() {}"));
    core.take_out(a);
    core.take_out(b);
    core.agent_types(A_PATH, 10..10, "// By an agent.\n");
    core.settle(A_PATH);

    core.undo();
    core.undo();

    assert_eq!(
        core.shows(),
        [
            (a, "fn a() {}\n".to_string()),
            (b, "fn b() {}\n".to_string())
        ]
    );
}

/// The section `### B` is emptied while the one around it is away. Both end at the same byte, so the text that comes
/// back is put at the very end of both.
#[test]
fn a_text_that_comes_back_goes_into_the_away_block_that_had_it_too() {
    let core = Core::over("notes.md", "# All\n\n## T\n\n### B\n\nb\n");
    let around = core.add("notes.md", "## T");
    core.take_out(around);
    let inside = core.add("notes.md", "### B");
    core.empty(inside);

    core.undo();
    assert_eq!(core.shows(), [(inside, "### B\n\nb\n".to_string())]);
    core.undo();

    assert_eq!(core.shows(), [(around, "## T\n\n### B\n\nb\n".to_string())]);
}

/// `b` was emptied, and the blank line typed in its block is gone again. As that is all made once more, the first
/// redo leaves `b` empty right above `c`, and a finding gives its place to `c`. With `c` out no block is there any
/// more, so the line that comes and goes is in none. It is still said whose it was.
#[test]
fn a_text_that_is_in_no_block_any_more_is_named_by_the_block_it_was_typed_in() {
    let core = Core::over(A_PATH, SCENE);
    core.add(A_PATH, "fn b() {");
    core.add(A_PATH, "fn c() {}");
    core.empty(1);
    core.take_out(2);
    core.type_in(1, 0..0, "\n");
    core.type_in(1, 0..1, "");
    for _ in 0..4 {
        core.undo();
    }

    core.redo();
    core.settle(A_PATH);
    assert_eq!(core.order(), [2]);
    assert_turned(&core.redo(), &[], &[]);

    assert_turned(&core.redo(), &[], &[1]);
    assert_turned(&core.redo(), &[], &[1]);
    assert_turned(&core.undo(), &[], &[1]);
}

/// An agent put the section `## B` in the place of all that was in it, with the paragraph `beta` anew, so block 1 is
/// lost. The line end that was typed at its end is still there, and the undo takes it out where nobody sees it.
#[test]
fn a_text_typed_in_a_block_that_is_lost_is_named_by_it() {
    let core = Core::over(MARKDOWN.path, MARKDOWN.text);
    core.add(MARKDOWN.path, "beta");
    core.type_in(1, 5..5, "\n");
    for (first_line, text) in &MARKDOWN.by_an_agent[2..4] {
        core.agent_replaces(MARKDOWN.path, first_line, text);
    }

    assert_turned(&core.undo(), &[], &[1]);
    assert_eq!(core.block(1).state, BlockState::Lost);
}

// Other blocks over it

#[test]
fn a_block_stays_away_while_a_larger_one_shows_its_text() {
    let core = Core::with_at_and_now();
    core.type_in(2, 51..51, "(");
    core.take_out(2);
    // The text does not parse with the `(`, so the whole file is added.
    core.take_out(1);
    let whole = core.add(A_PATH, "file");

    assert_turned(&core.undo(), &[], &[1]);
    assert_turned(&core.undo(), &[], &[2]);
    assert_turned(&core.undo(), &[], &[]);

    assert_eq!(core.shows(), [(whole, VERSION_A.to_string())]);
}

#[test]
fn a_block_that_comes_back_takes_the_place_of_those_inside_it() {
    let core = Core::over(A_PATH, VERSION_A);
    let clock = core.add(A_PATH, IMPL_CLOCK);
    core.take_out(clock);
    let now = core.add(A_PATH, FN_NOW);
    core.type_in(now, 51..51, "(");

    core.undo();
    assert_turned(&core.undo(), &[clock], &[]);
    assert_eq!(core.order(), [clock]);

    assert_turned(&core.redo(), &[now], &[]);
    assert_eq!(core.order(), [now]);
    core.redo();
    assert!(core.block(now).text.contains("self.time("));
}

/// The section `## B` is much larger than the paragraph `beta` at its end. Yet it does not hold the line below `beta`,
/// which is not in it: were `beta` to go for it, that line would be shown nowhere.
#[test]
fn a_block_stays_away_while_a_shown_one_reaches_out_of_it() {
    let text = "# R\n\n## B\n\nA paragraph that makes the section the larger one.\n\nbeta\n";
    let core = Core::over("r.md", text);
    core.add("r.md", "## B");
    core.take_out(1);
    core.add("r.md", "beta");
    core.type_in(2, 5..5, "more text\n");
    let typed_at = core.text("r.md").find("more").unwrap();
    core.agent_types("r.md", typed_at..typed_at + 4, "less");

    assert!(core.try_to_undo().is_err());
    assert_turned(&core.undo(), &[], &[1]);
    assert_eq!(core.shows(), [(2, "beta\nless text\n".to_string())]);
}

/// The same with nobody else: what was typed at the end of the first pair is the start of the second one.
#[test]
fn a_block_stays_away_while_a_shown_one_begins_in_it() {
    let core = Core::over("a.toml", "[a]\nlonger = 1\ny = 2\n");
    core.add("a.toml", "longer = 1");
    core.type_in(1, 11..11, "w11");
    core.take_out(1);
    core.settle("a.toml");
    core.add("a.toml", "w11y = 2");

    assert_turned(&core.undo(), &[], &[1]);
    assert_eq!(core.shows(), [(2, "w11y = 2\n".to_string())]);
}

/// The block was one as it went, and an agent made two definitions of it. They come back as two blocks, and the redo
/// takes out both, as `space x` left nothing on the screen.
#[test]
fn a_block_that_is_divided_as_it_comes_back_goes_whole() {
    let core = Core::over(A_PATH, SCENE);
    core.add(A_PATH, "fn b() {");
    core.take_out(1);
    core.agent_replaces(A_PATH, "fn b() {", "fn b() {}\n\n    fn helper() {}");
    assert_turned(&core.undo(), &[1], &[]);
    assert_eq!(core.order(), [1, 2]);

    core.redo();
    assert!(core.order().is_empty());
    assert_turned(&core.undo(), &[1, 2], &[]);
    assert_eq!(core.order(), [1, 2]);
}

#[test]
fn the_same_definition_added_again_stays() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    let again = core.add(A_PATH, FN_NOW);

    assert_turned(&core.undo(), &[], &[2]);

    assert_eq!(core.order(), [1, again]);
}

/// The block that is in the way is taken out too, and then nothing is in the way any more.
#[test]
fn each_of_two_blocks_of_one_definition_comes_back_in_its_turn() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    let again = core.add(A_PATH, FN_NOW);
    core.take_out(again);

    assert_turned(&core.undo(), &[again], &[]);
    assert_turned(&core.undo(), &[], &[2]);
    assert_eq!(core.order(), [1, again]);
}

// What is told

#[test]
fn who_watches_is_told_of_each_step_and_never_of_an_away_block() {
    let core = Core::with_at_and_now();
    let mut watching = Watching(core.blocks());
    told(&core.documents);

    let mut hear = |expected: &[u64]| {
        for event in told(&core.documents) {
            watching.take(event);
        }
        assert_eq!(numbers(&watching.0), expected);
        assert_eq!(as_shown(&watching.0), as_shown(&core.blocks()));
    };
    core.type_in(2, 51..51, "(");
    core.follow();
    hear(&[1, 2]);
    core.take_out(2);
    hear(&[1]);
    core.type_in(1, 0..0, "// Why.\n");
    core.follow();
    hear(&[1]);
    core.undo();
    core.follow();
    core.undo();
    hear(&[1, 2]);
    core.redo();
    hear(&[1]);
    core.undo();
    core.undo();
    core.follow();
    hear(&[1, 2]);
}

/// An undo names the change that it made in the blocks that were there, and gives the block that came back in full.
#[test]
fn a_turn_of_blocks_alone_tells_no_change() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    told(&core.documents);

    let undone = core.undo();

    assert_eq!((undone.group, undone.changes), (GroupNumber(1), Vec::new()));
    let told = told(&core.documents);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = &told[..] else {
        panic!("one list: {told:?}");
    };
    assert_eq!(*order, block_numbers(&[1, 2]));
    assert_eq!(*blocks, [core.block(2)]);
}

// --- What `space w` saves -----------------------------------------------------------------------

#[test]
fn the_last_block_goes_with_edits_unsaved_and_they_are_saved() {
    let core = Core::with_at_and_now();
    core.type_in(2, 51..51, "(");
    core.take_out(1);
    core.take_out(2);
    assert!(core.order().is_empty());

    assert_eq!(core.space_w(), [A_PATH]);

    assert_eq!(core.disk.read(A_PATH).unwrap(), core.text(A_PATH));
    assert_ne!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.space_w(), NO_FILE);
}

#[test]
fn a_new_file_whose_block_was_taken_out_is_still_saved() {
    let core = Core::over(A_PATH, VERSION_A);
    let new = CreateFileRequest {
        file: file("src/new.rs"),
        text: String::new(),
        author: Author::Person,
    };
    create_file(&core.workspace, &new).unwrap();
    let added = core.try_to_add("src/new.rs", None, Place::Bottom).unwrap();
    core.take_out(added.block.number.0);
    assert_eq!(core.disk.read("src/new.rs"), None);

    assert_eq!(core.space_w(), ["src/new.rs"]);

    assert_eq!(core.disk.read("src/new.rs").as_deref(), Some(""));
}

#[test]
fn the_files_of_shown_blocks_are_saved_before_those_of_away_ones() {
    let core = Core::with_at_and_now();
    core.disk.write(NOTES, "one\n");
    let notes = core.add(NOTES, "file");
    core.type_in(1, 0..0, "// ");
    core.type_in(notes, 0..0, "x");
    core.take_out(1);
    core.take_out(2);

    assert_eq!(core.space_w(), [NOTES, A_PATH]);
}

#[test]
fn a_block_that_was_saved_while_away_comes_back_and_is_saved_again() {
    let core = Core::with_at_and_now();
    core.take_out(1);
    core.type_in(2, 51..51, "(");
    core.take_out(2);
    core.space_w();

    assert_turned(&core.undo(), &[2], &[]);
    core.type_in(2, 52..52, ")");

    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH).unwrap(), core.text(A_PATH));
}

/// `now` is typed in and taken out, and 1,024 groups are typed in another file after that: no undo leads to it.
fn with_an_away_block_that_no_undo_shows() -> Core {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(NOTES, "one\n");
    let now = core.add(A_PATH, FN_NOW);
    let notes = core.add(NOTES, "file");
    core.type_in(now, 51..51, "(");
    core.take_out(now);
    for _ in 0..1_024 {
        core.type_in(notes, 0..0, "x");
    }
    core
}

#[test]
fn a_block_that_no_undo_shows_is_forgotten_once_its_file_is_saved() {
    let core = with_an_away_block_that_no_undo_shows();

    assert_eq!(core.space_w(), [NOTES, A_PATH]);

    // No block is of the file any more, so what an agent does there is not this document's.
    core.agent_types(A_PATH, 0..0, "// ");
    assert_eq!(core.space_w(), NO_FILE);
}

#[test]
fn a_block_that_an_undo_shows_is_kept_once_its_file_is_saved() {
    let core = Core::with_at_and_now();
    core.type_in(2, 51..51, "(");
    core.take_out(1);
    core.take_out(2);
    assert_eq!(core.space_w(), [A_PATH]);

    core.agent_types(A_PATH, 0..0, "// ");
    let saved = core.disk.read(A_PATH);

    // Nobody sees the file here, so what the agent has half made stays the agent's.
    assert_eq!(core.space_w(), NO_FILE);
    assert_eq!(core.disk.read(A_PATH), saved);
    // Once a block of it is shown the file is saved as ever.
    assert_turned(&core.undo(), &[2], &[]);
    assert_eq!(core.space_w(), [A_PATH]);
    // It went once more since that save.
    core.redo();
    core.agent_types(A_PATH, 0..0, "// ");
    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.space_w(), NO_FILE);
}

/// An agent leaves nothing of `now` but the blank line that was typed in it, so its block stays away. The next undo
/// takes that line out: the person changed the file again, though they see no block of it.
#[test]
fn an_undo_that_changes_a_file_of_away_blocks_has_it_saved_once_more() {
    let core = Core::with_at_and_now();
    core.take_out(1);
    let first_line = "    fn now(&self) -> SystemTime {\n";
    core.type_in(2, first_line.len()..first_line.len(), "\n");
    core.take_out(2);
    assert_eq!(core.space_w(), [A_PATH]);
    let start = core.text(A_PATH).find(first_line).unwrap();
    let blank = start + first_line.len();
    let rest = "        self.time\n    }\n".len();
    core.agent_types(A_PATH, blank + 1..blank + 1 + rest, "");
    core.agent_types(A_PATH, start..blank, "");

    assert_turned(&core.undo(), &[], &[2]);
    assert_eq!(core.space_w(), NO_FILE);

    assert_turned(&core.undo(), &[], &[2]);
    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH).unwrap(), core.text(A_PATH));
}

#[test]
fn a_block_whose_file_was_not_saved_is_not_forgotten() {
    let core = with_an_away_block_that_no_undo_shows();
    core.disk.write(A_PATH, "// Another program's.\n");
    assert_eq!(core.space_w(), [NOTES]);

    core.disk.write(A_PATH, VERSION_A);

    assert_eq!(core.space_w(), [A_PATH]);
}

/// An agent saves the file that a person typed in and took out of the document, and then changes it again. All that the
/// person did there is on the disk, so what the agent has half made since stays the agent's. That is so as well where
/// the core hears of the save only after the change.
#[test]
fn whoever_saves_the_file_the_away_blocks_of_it_wait_for_no_save() {
    let core = Core::with_at_and_now();
    core.type_in(2, 51..51, "(");
    core.take_out(1);
    core.take_out(2);
    save_as_an_agent(&core);
    let saved = core.disk.read(A_PATH);

    core.agent_types(A_PATH, 0..0, "// ");
    core.follow();

    assert_eq!(core.space_w(), NO_FILE);
    assert_eq!(core.disk.read(A_PATH), saved);
}

/// The core hears of the agent's save only after the person has undone what was saved. So it is not on the disk yet.
#[test]
fn a_save_from_before_the_last_change_of_a_person_leaves_the_away_blocks_waiting() {
    let core = Core::with_at_and_now();
    core.type_in(2, 51..51, "(");
    save_as_an_agent(&core);
    core.undo();
    core.take_out(1);
    core.take_out(2);
    core.follow();

    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH).unwrap(), core.text(A_PATH));
}

fn save_as_an_agent(core: &Core) {
    let request = SaveFileRequest {
        file: Some(file(A_PATH)),
        author: AGENT,
    };
    save_file(&core.workspace, &request).unwrap();
}

/// An agent changes the file and saves it, while the window shows no block of it. The window has to know which version
/// is on the disk: the block that an undo shows again may change back to the text from before, which is not saved then.
#[test]
fn a_save_is_told_also_while_all_blocks_of_the_file_are_away() {
    let core = Core::over(A_PATH, SCENE);
    core.add(A_PATH, "fn d() {}");
    core.take_out(1);
    core.agent_replaces(A_PATH, "fn d() {}", "fn d() -> u8 {}");
    core.follow();
    told(&core.documents);

    save_as_an_agent(&core);
    core.follow();
    let told = told(&core.documents);
    assert!(
        matches!(told[..], [DocumentEvent::FileSaved { .. }]),
        "{told:?}"
    );
}

/// The blocks as a window has them that read the document once and was told all since.
struct Watching(Vec<BlockNow>);

impl Watching {
    fn take(&mut self, event: DocumentEvent) {
        match event {
            DocumentEvent::BlockChanged { change, .. } => {
                let mut blocks = self.0.iter_mut();
                let block = blocks.find(|block| block.number == change.block);
                let block = block.expect("a change is told of a block that is there");
                if block.state == BlockState::Shown && !block.last_change.holds(change.number) {
                    assert_eq!(block.version, change.old);
                    assert_eq!(block.finding, change.finding);
                    block.text = after_edits(&block.text, &change.edits);
                    block.version = change.new;
                    block.lines = change.lines;
                    block.last_change = LastChange::Numbered(change.number);
                }
            }
            DocumentEvent::BlockLost { block, .. } => {
                let mut blocks = self.0.iter_mut();
                let lost = blocks.find(|held| held.number.0 == block);
                let lost = lost.expect("a loss is told of a block that is there");
                lost.state = BlockState::Lost;
                lost.text.clear();
            }
            DocumentEvent::BlocksChanged { order, blocks, .. } => {
                let in_full = |number: &BlockNumber| {
                    let mut told = blocks.iter().chain(&self.0);
                    let block = told.find(|block| block.number == *number);
                    block.expect("a new block is told in full").clone()
                };
                self.0 = order.iter().map(in_full).collect();
            }
            DocumentEvent::FileSaved { .. } => {}
        }
    }
}

/// What a window shows of `blocks`: a lost one has no text.
fn as_shown(blocks: &[BlockNow]) -> Vec<(u64, BlockState, String)> {
    let blocks = blocks.iter();
    blocks
        .map(|block| (block.number.0, block.state.clone(), block.text.clone()))
        .collect()
}

// All of it, in any order

/// Methods that touch, one that does not, a blank line, and a function outside the `impl`.
const SCENE: &str = "struct S;\n\nimpl S {\n    fn a() {}\n\n    fn b() {\n        one();\n    }\n    fn c() {}\n}\n\nfn d() {}\n";

/// The first lines of the nodes that are blocks at first.
const RUST: Scene = Scene {
    path: A_PATH,
    text: SCENE,
    at_first: &["fn a() {}", "fn b() {", "fn d() {}"],
    typed: &[
        "",
        "\n",
        "x",
        "}",
        "// why\n",
        "    fn e() {}\n",
        "\nfn f() {\n    1\n}\n",
    ],
    by_an_agent: &[
        ("fn a() {}", "fn a() {\n        two();\n    }"),
        ("fn b() {", "fn b() {}\n\n    fn helper() {}"),
        ("impl S {", "impl S {}"),
        ("fn d() {}", "// d\nfn d() {}"),
        ("one();", "one_and_more();"),
    ],
};

/// Sections in sections, and paragraphs that become one when what is between them goes.
const MARKDOWN: Scene = Scene {
    path: "notes.md",
    text: "# T\n\nIt.\n\n## A\n\na\n\n## B\n\nb and\nmore of it\n\nbeta\n",
    at_first: &["## A", "beta"],
    typed: &["", "\n", "x", "\n\n", "# C\n", "\n## D\n\nd\n", "- one\n"],
    by_an_agent: &[
        ("## A", "## A\n\ntwo"),
        ("b and", "b"),
        ("beta", "### New\n\nbeta"),
        ("## B", "## B\n\n### Sub\n\nbeta"),
        ("It.", "It.\n\nAnd more."),
    ],
};

/// Pairs that touch, which become one when the line end between them goes, and a table right below a comment.
const TOML: Scene = Scene {
    path: "a.toml",
    text: "top = 1\n\n[a]\nlonger = 1\ny = 2\n# why\n[[b]]\nz = 3\n",
    at_first: &["longer = 1", "y = 2", "[[b]]"],
    typed: &["", "\n", "x", "w11", "# c\n", "k = 1\n", "\n[d]\nq = 1\n"],
    by_an_agent: &[
        ("longer = 1", "longer = 1\nmore = 2"),
        ("y = 2", "y = 22222222"),
        ("[a]", "[a]\ny = 2"),
        ("[[b]]", "[[b]]\nz = 3\n\n[c]\nz = 3"),
        ("top = 1", "# top\ntop = 1"),
    ],
};

/// Lines that end as on Windows, letters of several bytes, and no line end after the last line.
const WINDOWS: Scene = Scene {
    path: "src/windows.rs",
    text: "// é\r\nimpl S {\r\n    /// ü\r\n    fn a() {} // ß\r\n\r\n    fn b() {}\r\n}\r\n\r\n#[x]\r\nfn d() { \"日本\" }",
    at_first: &["fn a() {}", "fn b() {}", "fn d() { \"日本\" }"],
    typed: &[
        "",
        "\r\n",
        "é",
        "日",
        "// ü\r\n",
        "    fn e() {}\r\n",
        "\r\nfn f() {}",
    ],
    by_an_agent: &[
        ("fn a() {}", "fn a() {\r\n        é();\r\n    }"),
        ("fn b() {}", "fn b() {}\r\n\r\n    fn ö() {}"),
        ("impl S {", "impl S {}"),
        ("fn d() { \"日本\" }", "fn d() {}\r\n"),
    ],
};

const SCENES: [&Scene; 4] = [&RUST, &MARKDOWN, &TOML, &WINDOWS];

/// A file, and what is done to it.
#[derive(Debug)]
struct Scene {
    path: &'static str,
    text: &'static str,
    /// The first lines of the nodes that are blocks at first.
    at_first: &'static [&'static str],
    /// What a person types, or an agent.
    typed: &'static [&'static str],
    /// The first line of a node, and what an agent puts in place of it.
    by_an_agent: &'static [(&'static str, &'static str)],
}

/// Where in a text something is typed.
#[derive(Clone, Debug)]
enum Spot {
    Start,
    End,
    /// Before the last line end, where `o` opens a line.
    EndOfTheLastLine,
    All,
    /// In place of so many bytes.
    At(Index, usize),
}

impl Spot {
    fn in_text(&self, text: &str) -> Range<usize> {
        let end_of_the_last_line = text.strip_suffix('\n').unwrap_or(text).len();
        match self {
            Spot::Start => 0..0,
            Spot::End => text.len()..text.len(),
            Spot::EndOfTheLastLine => end_of_the_last_line..end_of_the_last_line,
            Spot::All => 0..text.len(),
            Spot::At(at, taken) => {
                let start = at.index(text.len() + 1);
                at_a_letter(text, start)..at_a_letter(text, text.len().min(start + taken))
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Step {
    /// Which of the blocks, where in it, and which of the texts of the scene.
    Type(Index, Spot, Index),
    TakeOut(Index),
    /// The definition around a byte of a block.
    Delete(Index, Index),
    Add(Index, Place),
    /// An agent replaces a node, which is a guess.
    Replace(Index),
    /// An agent types in the file, which is exact.
    Put(Spot, Index),
    Undo,
    Redo,
    Save,
    Follow,
    Settle,
}

/// `byte`, or the first byte of the letter that it is inside.
fn at_a_letter(text: &str, byte: usize) -> usize {
    let mut starts = (0..=byte).rev();
    starts.find(|start| text.is_char_boundary(*start)).unwrap()
}

fn spot() -> impl Strategy<Value = Spot> {
    let taken = (0..30_usize).prop_map(|taken| taken.saturating_sub(10));
    prop_oneof![
        1 => Just(Spot::Start),
        2 => Just(Spot::End),
        1 => Just(Spot::EndOfTheLastLine),
        2 => Just(Spot::All),
        4 => (any::<Index>(), taken).prop_map(|(at, taken)| Spot::At(at, taken)),
    ]
}

/// What a person does.
fn by_a_person() -> impl Strategy<Value = Step> {
    let place = select(vec![Place::Top, Place::Bottom]);
    prop_oneof![
        8 => (any::<Index>(), spot(), any::<Index>())
            .prop_map(|(block, at, text)| Step::Type(block, at, text)),
        6 => any::<Index>().prop_map(Step::TakeOut),
        4 => (any::<Index>(), any::<Index>()).prop_map(|(block, at)| Step::Delete(block, at)),
        4 => (any::<Index>(), place).prop_map(|(node, place)| Step::Add(node, place)),
        6 => Just(Step::Undo),
        4 => Just(Step::Redo),
        1 => Just(Step::Save),
        3 => Just(Step::Follow),
        5 => Just(Step::Settle),
    ]
}

fn by_an_agent() -> impl Strategy<Value = Step> {
    prop_oneof![
        any::<Index>().prop_map(Step::Replace),
        (spot(), any::<Index>()).prop_map(|(at, text)| Step::Put(at, text)),
    ]
}

/// The steps as they are played, and who watches.
struct Run {
    scene: &'static Scene,
    /// Whether an agent changed the file. An edit of a person may then be outside the block it was typed in.
    agent_was_here: bool,
    /// The groups that deleted a definition. The question named what goes, so it need not be shown.
    deleted: Vec<GroupNumber>,
    core: Core,
    watching: Watching,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Undo,
    Redo,
}

impl Run {
    fn of(scene: &'static Scene) -> Run {
        let core = Core::over(scene.path, scene.text);
        for first_line in scene.at_first {
            core.add(scene.path, first_line);
        }
        told(&core.documents);
        Run {
            agent_was_here: false,
            deleted: Vec::new(),
            scene,
            watching: Watching(core.blocks()),
            core,
        }
    }

    /// Does `step`, and holds what comes of it against what is to be so after every step.
    fn play(&mut self, step: &Step) {
        let Scene { path, typed, .. } = *self.scene;
        self.agent_was_here |= matches!(step, Step::Replace(_) | Step::Put(..));
        match step {
            Step::Type(block, at, text) => self.type_in_a_block(block, at, text.get(typed)),
            Step::TakeOut(block) => {
                let blocks = self.core.blocks();
                if !blocks.is_empty() {
                    self.core.take_out(block.get(&blocks).number.0);
                }
            }
            Step::Delete(block, at) => self.delete(block, at),
            Step::Add(node, place) => self.add(node, *place),
            Step::Replace(which) => {
                let (first_line, text) = which.get(self.scene.by_an_agent);
                let nodes = self.core.nodes(path);
                let is_it = |node: &NodeLine| node.first_line == *first_line && !is_a_root(node);
                if nodes.iter().any(is_it) {
                    self.core.agent_replaces(path, first_line, text);
                }
            }
            Step::Put(at, text) => {
                let range = at.in_text(&self.text());
                self.core.agent_types(path, range, text.get(typed));
            }
            Step::Undo => drop(self.turn(Way::Undo)),
            Step::Redo => drop(self.turn(Way::Redo)),
            Step::Save => drop(self.core.space_w()),
            Step::Follow => self.core.follow(),
            Step::Settle => self.core.settle(path),
        }
        for event in told(&self.core.documents) {
            self.watching.take(event);
        }
        self.assert_the_blocks_are_the_file_s();
    }

    fn type_in_a_block(&self, block: &Index, at: &Spot, text: &str) {
        let mut shown = self.core.blocks();
        shown.retain(|block| block.state == BlockState::Shown);
        if shown.is_empty() {
            return;
        }
        let block = block.get(&shown);
        let range = at.in_text(&block.text);
        self.core
            .try_to_type(block, range, text, InGroup::New)
            .unwrap();
    }

    /// Adds any node, also one that a block shows, or one that takes the place of others.
    fn add(&self, node: &Index, place: Place) {
        let path = self.scene.path;
        let nodes = self.core.nodes(path);
        if !nodes.is_empty() {
            let added = self.core.try_to_add(path, Some(node.get(&nodes)), place);
            let is_in_the_way = matches!(
                added,
                Err(DocumentsRefusal::BlockOverlaps { .. }
                    | DocumentsRefusal::Workspace(Refusal::SharesALine { .. }))
            );
            assert!(added.is_ok() || is_in_the_way, "{added:?}");
        }
    }

    /// Deletes the definition around a byte of a block. No text that is still there is hidden by that, an undo gives the
    /// file's text back byte for byte and every block with it, and a redo deletes the same.
    fn delete(&mut self, block: &Index, at: &Index) {
        let blocks = self.core.blocks();
        let mut shown = blocks.clone();
        shown.retain(|block| block.state == BlockState::Shown);
        if shown.is_empty() {
            return;
        }
        let block = block.get(&shown);
        let byte = at_a_letter(&block.text, at.index(block.text.len() + 1));
        let found = match self.core.definition_at(block, byte) {
            Ok(Some(found)) => found,
            Ok(None) | Err(DocumentsRefusal::Workspace(Refusal::NotParsing { .. })) => return,
            Err(refusal) => panic!("{refusal:?}"),
        };
        let before = self.text();
        let deleted = match self.core.try_to_delete(&found) {
            Ok(deleted) => deleted,
            Err(DocumentsRefusal::Workspace(_)) => {
                assert_eq!((self.text(), self.core.blocks()), (before, blocks));
                return;
            }
            Err(refusal) => panic!("{refusal:?}"),
        };
        self.deleted.push(deleted.group);
        let (after, blocks_after) = (self.text(), self.core.blocks());
        let hidden = Seen::of(&before, &blocks).lost_in(&Seen::of(&after, &blocks_after));
        assert!(hidden.is_empty(), "{hidden:?}:\n{before}\n---\n{after}");

        self.core.undo();
        assert_eq!(self.text(), before);
        assert_eq!(as_shown(&self.core.blocks()), as_shown(&blocks));
        self.core.redo();
        assert_eq!(self.text(), after);
        assert_eq!(as_shown(&self.core.blocks()), as_shown(&blocks_after));
    }

    /// Undoes or redoes, and checks that whatever it changed is shown now, or that it says which block stayed away.
    fn turn(&self, way: Way) -> Result<Undone, DocumentsRefusal> {
        let (before, blocks_before) = (self.text(), self.core.blocks());
        let undone = match way {
            Way::Undo => self.core.try_to_undo()?,
            Way::Redo => self.core.try_to_redo()?,
        };
        let (after, blocks) = (self.text(), self.core.blocks());
        assert!(
            shows_all_that_changed(&before, &after, &blocks)
                || !undone.stayed_away.is_empty()
                || self.deleted.contains(&undone.group),
            "a change is not shown, and nothing is said:\n{before}\n---\n{after}\n---\n{blocks:?}"
        );
        let mut shown = blocks
            .iter()
            .filter(|block| block.state == BlockState::Shown);
        assert!(
            self.agent_was_here
                || !self.deleted.is_empty()
                || !shown.any(|block| undone.stayed_away.contains(&block.number)),
            "{undone:?} names a block that is shown: {blocks:?}"
        );
        self.assert_nothing_is_hidden(way, (&before, blocks_before), (&after, &blocks));
        Ok(undone)
    }

    /// Checks that no text that is shown before a turn is still there and shown nowhere after it, but in a block that a
    /// redo takes out.
    fn assert_nothing_is_hidden(
        &self,
        way: Way,
        (before, mut blocks_before): (&str, Vec<BlockNow>),
        (after, blocks): (&str, &[BlockNow]),
    ) {
        if way == Way::Redo {
            let there = numbers(blocks);
            blocks_before.retain(|block| there.contains(&block.number.0));
        }
        // A text that is twice on its line does not say where its block is.
        blocks_before.retain(|block| places_of(before, block).len() == 1);
        let hidden = Seen::of(before, &blocks_before).lost_in(&Seen::of(after, blocks));
        assert!(
            hidden.is_empty(),
            "{hidden:?} is shown no more:\n{before}\n---\n{after}\n---\n{blocks_before:?}\n---\n{blocks:?}"
        );
    }

    fn assert_the_blocks_are_the_file_s(&self) {
        let text = self.text();
        let blocks = self.core.blocks();
        let shown: Vec<&BlockNow> = blocks
            .iter()
            .filter(|block| block.state == BlockState::Shown)
            .collect();
        for (at, one) in shown.iter().enumerate() {
            assert!(!places_of(&text, one).is_empty(), "{one:?} is not in it");
            for other in &shown[at + 1..] {
                assert!(
                    one_above_the_other(&text, one, other)
                        || one_above_the_other(&text, other, one),
                    "{one:?} and {other:?} share a byte"
                );
            }
        }
        assert_eq!(numbers(&self.watching.0), numbers(&blocks));
        for (told, read) in self.watching.0.iter().zip(&blocks) {
            if told.last_change == read.last_change {
                assert_eq!((&told.text, told.lines), (&read.text, read.lines));
            }
        }
    }

    fn text(&self) -> String {
        self.core.text(self.scene.path)
    }
}

/// Whether `before` and `after` are alike outside the `blocks`, which show stretches of `after`.
fn shows_all_that_changed(before: &str, after: &str, blocks: &[BlockNow]) -> bool {
    let shown = blocks
        .iter()
        .filter(|block| block.state == BlockState::Shown);
    let mut ways: Vec<Vec<Range<usize>>> = vec![Vec::new()];
    for block in shown {
        let places = places_of(after, block);
        ways = ways
            .iter()
            .flat_map(|way| {
                let with = |place: &Range<usize>| [&way[..], std::slice::from_ref(place)].concat();
                places.iter().map(with).collect::<Vec<_>>()
            })
            .collect();
    }
    ways.into_iter().any(|mut way| {
        way.sort_by_key(|place| (place.start, place.end));
        is_alike_outside(before, after, &way)
    })
}

/// Whether all of `after` that is in none of `places`, which are down the text, is in `before` in the same order: what
/// is above the first at its start, and what is below the last at its end.
fn is_alike_outside(before: &str, after: &str, places: &[Range<usize>]) -> bool {
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        return before == after;
    };
    let Some(mut rest) = before.strip_prefix(&after[..first.start]) else {
        return false;
    };
    let Some(between) = rest.strip_suffix(&after[last.end..]) else {
        return false;
    };
    rest = between;
    places.windows(2).all(|two| {
        let gap = after.get(two[0].end..two[1].start).unwrap_or_default();
        let found = rest.find(gap);
        rest = found.map_or(rest, |at| &rest[at + gap.len()..]);
        found.is_some()
    })
}

/// A text, and the bytes of it that some blocks show.
struct Seen<'a> {
    text: &'a str,
    places: Vec<Range<usize>>,
}

impl<'a> Seen<'a> {
    fn of(text: &'a str, blocks: &[BlockNow]) -> Seen<'a> {
        let shown = blocks
            .iter()
            .filter(|block| block.state == BlockState::Shown);
        Seen {
            text,
            places: shown.flat_map(|block| places_of(text, block)).collect(),
        }
    }

    fn has(&self, byte: usize) -> bool {
        self.places.iter().any(|place| place.contains(&byte))
    }

    /// The bytes that are seen here, are surely still there in `after` and are not seen in it. Blanks do not count. What
    /// is still there is what the two texts begin and end with alike. A byte that may be of the one or the other, as the
    /// text around the change repeats, does not count either.
    fn lost_in(&self, after: &Seen<'_>) -> Vec<usize> {
        let (old, new) = (self.text.as_bytes(), after.text.as_bytes());
        let alike =
            |one: &mut dyn Iterator<Item = (&u8, &u8)>| one.take_while(|(a, b)| a == b).count();
        let above = alike(&mut old.iter().zip(new));
        let below = alike(&mut old.iter().rev().zip(new.iter().rev()));
        let shorter = old.len().min(new.len());
        let (above, below) = (above.min(shorter - below), below.min(shorter - above));
        let where_now = |byte: usize| {
            if byte < above {
                Some(byte)
            } else if byte >= old.len() - below {
                Some(byte + new.len() - old.len())
            } else {
                None
            }
        };
        let seen =
            (0..old.len()).filter(|byte| self.has(*byte) && !old[*byte].is_ascii_whitespace());
        seen.filter(|byte| where_now(*byte).is_some_and(|now| !after.has(now)))
            .collect()
    }
}

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_229),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// A person types, takes blocks out, adds some, and undoes and redoes, while an agent changes the file.
    ///
    /// - No two blocks that are shown share a byte, each has the text of its file, and who watches has the same.
    /// - No undo or redo changes a byte outside the blocks that are shown after it without saying which stayed away.
    /// - No text that was shown before one is shown nowhere after it, but in a block that a redo takes out.
    #[test]
    fn a_turn_changes_nothing_that_is_not_seen(
        scene in select(&SCENES[..]),
        steps in prop::collection::vec(prop_oneof![5 => by_a_person(), 1 => by_an_agent()], 1..40),
    ) {
        let mut run = Run::of(scene);
        for step in steps.iter().chain([&Step::Settle]) {
            run.play(step);
        }
    }

    /// Without an agent all of it can be undone, which gives the first text, and made again.
    #[test]
    fn all_that_a_person_did_is_undone_and_made_again(
        scene in select(&SCENES[..]),
        steps in prop::collection::vec(by_a_person(), 1..40),
    ) {
        let mut run = Run::of(scene);
        for step in &steps {
            run.play(step);
        }
        while run.core.try_to_redo().is_ok() {}
        let last = run.text();

        let turn_all = |run: &mut Run, step: &Step, way: Way| {
            loop {
                match run.turn(way) {
                    Ok(_) => run.play(step),
                    Err(refusal) => return refusal,
                }
            }
        };
        let refusal = turn_all(&mut run, &Step::Follow, Way::Undo);
        prop_assert_eq!(refusal, DocumentsRefusal::NothingToUndo);
        prop_assert_eq!(run.text(), scene.text);

        let refusal = turn_all(&mut run, &Step::Settle, Way::Redo);
        prop_assert_eq!(refusal, DocumentsRefusal::NothingToRedo);
        prop_assert_eq!(run.text(), last);
    }
}

proptest! {
    #![proptest_config(config())]

    /// While no block goes and nobody else changes the file, an undo has nothing to say of blocks.
    #[test]
    fn no_block_stays_away_that_nobody_took_out(
        scene in select(&SCENES[..]),
        steps in prop::collection::vec(by_a_person(), 1..40),
    ) {
        let mut run = Run::of(scene);
        for step in &steps {
            match step {
                Step::TakeOut(_) | Step::Add(..) | Step::Delete(..) => {}
                Step::Undo | Step::Redo => {
                    let way = if matches!(step, Step::Undo) { Way::Undo } else { Way::Redo };
                    if let Ok(undone) = run.turn(way) {
                        assert_turned(&undone, &[], &[]);
                    }
                }
                _ => run.play(step),
            }
        }
    }
}
