//! Code that a person puts into the notes with the list of the definitions: under which block it goes, what is typed behind
//! the key, and what is said where it cannot be put there.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused_by_an_older_core};
use support::found_list::{choices, found_rows, row_of, said};
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, TestCore, document, press};

const NOW: &str = "fn now(&self) -> SystemTime {";

/// Opens the list, types `now` and takes the one row.
const PUT_NOW: &str = "space a n o w enter";

/// The two buffers with blocks made of `old`, the notes of an older core, and with the keys in the first one of these.
fn on_the_notes(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
    core.read_the_repository();
    let mut two = TwoBuffers::over(core);
    two.press("space p");
    two
}

/// Each block of the notes as its depth, what it is and its first line, such as `1 code fn now(&self) -> SystemTime {`.
fn listed(two: &TwoBuffers) -> Vec<String> {
    let in_short = |block: &WireBlock| {
        let role = block.role.as_ref().expect("each block there has a role");
        let first_line = block.text.trim_start().lines().next().unwrap_or_default();
        format!("{} {} {first_line}", role.depth, role.kind)
    };
    let blocks = two.view(Buffer::Notes).blocks().iter();
    blocks.map(in_short).collect()
}

/// The first line of the block of the notes that the cursor is in.
fn line_of_the_block_with_the_cursor(two: &TwoBuffers) -> String {
    let notes = two.view(Buffer::Notes);
    let at = notes.selections()[0].head();
    let mut blocks = notes.blocks().iter();
    let block = blocks.find(|block| block.number == at.block).unwrap();
    block.text.trim_start().lines().next().unwrap().to_string()
}

#[test]
fn what_is_found_in_the_notes_is_put_under_the_note() {
    for with_both in [false, true] {
        let mut two = on_the_notes("a wish\nlater\n");
        if with_both {
            two.buffers.take(Input::Width { columns: 121 });
            two.press("space v ctrl-l");
        }

        two.press(PUT_NOW);

        let now = format!("1 code {NOW}");
        assert_eq!(listed(&two)[1..], [now], "{with_both}");
        assert_eq!(line_of_the_block_with_the_cursor(&two), NOW);
        assert_eq!(two.buffers.view().buffer(), Buffer::Notes);
        assert_eq!(two.mode(), Some("normal"));
        assert_eq!(two.view(Buffer::Code).blocks().len(), 1);
        assert_eq!(two.view(Buffer::Code).blocks()[0].kind, "file");
    }
}

#[test]
fn in_empty_notes_it_is_the_first_block() {
    let mut two = on_the_notes("");

    two.press(PUT_NOW);

    assert_eq!(listed(&two), [format!("0 code {NOW}")]);
}

/// Nothing is heard from the core between these keys.
#[test]
fn what_is_typed_behind_enter_goes_into_the_code() {
    let mut two = on_the_notes("a wish\n");
    two.press("space a n o w");

    two.press_at_once("enter O / / space x escape");
    two.settle();

    assert_eq!(listed(&two), ["0 note a wish", "1 code // x"]);
}

#[test]
fn a_question_on_the_code_tells_the_agent_of_it() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);

    two.press("space q w h y escape enter");

    let now = format!("1 code {NOW}");
    assert_eq!(
        listed(&two),
        ["0 note a wish", now.as_str(), "2 question why"]
    );
    let told = two.core.task_agents.programs.started()[0].input.clone();
    let code = format!("  code, {A_PATH}, lines 35 to 37:\n  {NOW}\n");
    assert!(told.contains(&code), "{told}");
}

#[test]
fn undo_takes_the_code_out() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);

    two.press("u");
    two.take_what_has_come();

    assert_eq!(listed(&two), ["0 note a wish"]);
}

#[test]
fn a_whole_file_is_put_there_too() {
    let mut two = on_the_notes("a wish\n");

    two.press(": f i n d _ f i l e enter f i x e d enter");

    let notes = two.view(Buffer::Notes).blocks();
    assert_eq!(listed(&two).len(), 2);
    assert!(listed(&two)[1].starts_with("1 code "), "{:?}", listed(&two));
    assert_eq!(
        (notes[1].kind.as_str(), notes[1].file.as_str()),
        ("file", A_PATH)
    );
}

#[test]
fn where_a_part_is_there_already_the_list_stays_and_says_so() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);

    two.press(": f i n d _ f i l e enter f i x e d enter");

    let why = format!("a part of it is in the notes already: `{NOW}`");
    assert_eq!(said(two.buffers.view()), Some(why));
    assert_eq!(choices(two.buffers.view()).label, "files: ");
    assert_eq!(listed(&two).len(), 2);
}

/// What the key puts there once, it goes to the second time.
#[test]
fn code_that_is_there_already_is_gone_to() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);
    two.press("g g");
    assert_eq!(line_of_the_block_with_the_cursor(&two), "a wish");

    two.press(PUT_NOW);

    assert_eq!(listed(&two).len(), 2);
    assert_eq!(line_of_the_block_with_the_cursor(&two), NOW);
}

// --- From the code in the notes to the code ---

/// The text of the code from the cursor on.
fn code_at_the_cursor(two: &TwoBuffers) -> String {
    let code = two.view(Buffer::Code);
    let at = code.selections()[0].head();
    let mut blocks = code.blocks().iter();
    let block = blocks.find(|block| block.number == at.block).unwrap();
    block.text[at.byte..].to_string()
}

#[test]
fn enter_on_code_goes_to_the_same_line_of_the_code() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);

    two.press("j enter");

    assert_eq!(two.buffers.view().buffer(), Buffer::Code);
    let here = code_at_the_cursor(&two);
    assert!(here.starts_with("self.time\n"), "{here}");
    assert_eq!(two.view(Buffer::Code).blocks().len(), 1);
    assert_eq!(listed(&two).len(), 2, "it stays in the notes");
}

/// No block of the code shows it, so one is added.
#[test]
fn enter_on_code_has_it_shown_in_the_code() {
    let mut two = on_the_notes("a wish\n");
    two.press("space p space X space p");
    two.press(PUT_NOW);

    two.press("j enter");

    let blocks = two.view(Buffer::Code).blocks();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].lines, (35, 37));
    assert!(code_at_the_cursor(&two).starts_with("self.time\n"));
    assert_eq!(listed(&two).len(), 2);
}

#[test]
fn enter_on_a_whole_file_has_all_of_it_shown_in_the_code() {
    let mut two = on_the_notes("a wish\n");
    two.press("space p space X space p");
    two.press(": f i n d _ f i l e enter f i x e d enter");
    let text = two.view(Buffer::Notes).blocks()[1].text.clone();

    two.press("j j enter");

    assert_eq!(two.view(Buffer::Code).blocks()[0].kind, "file");
    let third_line = text.lines().nth(2).unwrap();
    assert!(code_at_the_cursor(&two).starts_with(third_line.trim_start()));
}

#[test]
fn enter_on_code_that_is_gone_says_why() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);
    two.core.disk.delete(A_PATH);
    two.core.disk.tell_something_changed();
    two.take_until(Buffer::Notes, |view| view.blocks()[1].state == "lost");

    two.press("enter");

    assert_eq!(two.buffers.view().buffer(), Buffer::Notes);
    let why = format!(
        "no text for this block is found in {A_PATH} now: mend the file, or take the block out"
    );
    assert_eq!(two.buffers.view().status(), why);
}

/// An agent took the lines out, and the block shows none. That it is so is seen in the code too.
#[test]
fn enter_on_code_whose_lines_are_gone_goes_to_where_they_were() {
    let mut two = on_the_notes("a wish\n");
    two.press(PUT_NOW);
    two.core.agent_takes_out(A_PATH, NOW);
    two.take_what_has_come();

    two.press("enter");

    assert_eq!(two.buffers.view().buffer(), Buffer::Code);
    assert_eq!(two.view(Buffer::Code).blocks().len(), 1);
}

/// A file that does not parse has no definition that could be added, and the whole of it would take the place of `at`.
#[test]
fn enter_on_code_that_does_not_parse_leaves_the_code_as_it_is() {
    for keys in [&["i { escape", "enter"][..], &["i { escape enter"]] {
        let mut two = on_the_notes("a wish\n");
        two.press("space p space X space a a t enter");
        let shown = |two: &TwoBuffers| -> Vec<(u64, String)> {
            let blocks = two.view(Buffer::Code).blocks().iter();
            blocks.map(|it| (it.number, it.kind.clone())).collect()
        };
        let before = shown(&two);
        assert_eq!(before.len(), 1);
        assert_ne!(before[0].1, "file");
        two.press("space p");
        two.press(PUT_NOW);

        for keys in keys {
            two.press(keys);
        }
        two.take_what_has_come();

        assert_eq!(shown(&two), before);
        assert_eq!(
            two.view(Buffer::Code).status(),
            "that line cannot be shown: its file does not parse now, or other blocks of it are in the way"
        );
    }
}

/// The test says what the core says.
#[test]
fn an_older_core_is_said_to_be_older() {
    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    notes.take(Input::Resize { rows: 20 });
    notes.take(document(vec![]));
    notes.next_request();
    notes.take(answered(Answer::NoteBlocksOpen));
    notes.next_request();
    notes.take(document(vec![]));
    press(&mut notes, "space a");
    while let Some(request) = notes.next_request() {
        notes.take(match request {
            Request::LookAtTheDisk => answered(Answer::Looking),
            _ => found_rows(vec![row_of("now")], true),
        });
    }

    press(&mut notes, "enter");

    let row = row_of("now");
    let asked = Request::PutCodeHere {
        at: None,
        file: row.file,
        node: row.node,
        byte: None,
    };
    assert_eq!(notes.next_request(), Some(asked));
    notes.take(refused_by_an_older_core("put_code_here"));
    let is_older = "the core is older than this window and cannot do that: restart it";
    assert_eq!(said(&notes).as_deref(), Some(is_older));
}
