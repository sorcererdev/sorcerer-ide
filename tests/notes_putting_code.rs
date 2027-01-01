//! A person puts code into the notes: where it goes, what is there already, and what one undo takes back.

mod support;

use sorcerer_ide::documents::commands::add_block::Added;
use sorcerer_ide::documents::commands::fold_block::{FoldBlockRequest, fold_block};
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::main::TestStore;
use sorcerer_ide::documents::queries::every_block::every_block;
use sorcerer_ide::documents::{
    BlockNumber, ByteInFile, DocumentEvent, DocumentsRefusal, Fold, Role, RoleKind, ShownOrAway,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::notes::NotesRefusal;
use sorcerer_ide::notes::ToMake::{ANote, AQuestion, ATask};
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::put_code::{PutCodeRequest, put_code};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::workspace::{Author, Refusal};
use support::blocks_core::{BlocksCore, notes_document};
use support::document_core::{FN_AT, FN_NOW, IMPL_CLOCK, file};
use support::task_core::answers;
use support::{A_PATH, VERSION_A, held, told};

fn opened(old: &str) -> BlocksCore {
    let core = BlocksCore::with_old_notes(old);
    core.opens();
    core
}

/// The request to put the node of version A with this first line in, with the cursor in the block `at`.
fn of_node(core: &BlocksCore, at: Option<u64>, first_line: &str) -> PutCodeRequest {
    PutCodeRequest {
        at: at.map(BlockNumber),
        file: file(A_PATH),
        node: Some(held(core.tasks.core.node(A_PATH, first_line).id)),
        byte: None,
    }
}

fn puts(core: &BlocksCore, at: Option<u64>, first_line: &str) -> Added {
    put_code(&core.notes, &of_node(core, at, first_line)).unwrap()
}

fn asks(core: &BlocksCore, at: u64) -> u64 {
    let request = MakeHereRequest {
        at: Some(BlockNumber(at)),
        what: AQuestion,
    };
    make_here(&core.notes, &request).unwrap().block.number.0
}

fn gives(core: &BlocksCore, block: u64) {
    give_block(&core.notes, BlockNumber(block)).unwrap();
}

/// The agent of program 0 says `words`, or fails where there are none, and the notes say so.
fn ends(core: &BlocksCore, words: Option<&str>) {
    core.tasks.connects(0).unwrap();
    if let Some(words) = words {
        core.tasks.programs.prints(0, answers(words));
    }
    core.tasks.programs.ends(0);
    core.follows();
    write_answers(&core.notes);
}

/// Every block there is, folded away or not, as its number, its depth and what it is.
fn all(core: &BlocksCore) -> Vec<String> {
    let every = every_block(core.documents(), &notes_document()).unwrap();
    let shown = every.iter().filter(|block| block.is == ShownOrAway::Shown);
    shown
        .map(|block| {
            let role = block.role.as_ref().unwrap();
            format!("{} {} {}", block.number, role.depth, kind_of(role))
        })
        .collect()
}

fn kind_of(role: &Role) -> &'static str {
    match role.kind {
        RoleKind::Note => "note",
        RoleKind::Question(_) => "question",
        RoleKind::Task(_) => "task",
        RoleKind::Answer => "answer",
        RoleKind::Code => "code",
    }
}

fn in_sight(core: &BlocksCore) -> Vec<u64> {
    let blocks = core.blocks();
    blocks.iter().map(|block| block.number.0).collect()
}

fn folds(core: &BlocksCore, block: u64) {
    let request = FoldBlockRequest {
        document: notes_document(),
        block: BlockNumber(block),
        fold: Fold::Folded,
    };
    fold_block(core.documents(), &request).unwrap();
}

/// The blocks that the lists told of since have in full, each list by itself.
fn lists_told(core: &BlocksCore) -> Vec<Vec<u64>> {
    let events = told(core.documents()).into_iter();
    let lists = events.filter_map(|event| match event {
        DocumentEvent::BlocksChanged { blocks, .. } => {
            Some(blocks.iter().map(|block| block.number.0).collect())
        }
        _ => None,
    });
    lists.collect()
}

// --- Where it goes ---

#[test]
fn on_a_note_it_goes_below_all_that_is_under_it_and_one_deeper() {
    let core = opened("one\n- [ ] do it\n");

    let added = puts(&core, Some(1), FN_NOW);
    assert_eq!(all(&core), ["1 0 note", "3 1 code", "2 0 task"]);
    assert!(!added.was_there);
    assert!(added.block.text.trim_start().starts_with(FN_NOW));

    puts(&core, Some(1), FN_AT);
    assert_eq!(all(&core), ["1 0 note", "3 1 code", "4 1 code", "2 0 task"]);
}

#[test]
fn on_code_it_goes_below_that_and_all_under_it_as_deep() {
    let core = opened("one\n- [ ] do it\n");
    puts(&core, Some(1), FN_NOW);
    asks(&core, 3);

    puts(&core, Some(3), FN_AT);

    let shown = [
        "1 0 note",
        "3 1 code",
        "4 2 question",
        "5 1 code",
        "2 0 task",
    ];
    assert_eq!(all(&core), shown);
}

#[test]
fn on_what_is_not_sent_it_goes_under_it() {
    for (old, kind) in [
        ("- [?] why?\nlast\n", "question"),
        ("- [ ] do it\nlast\n", "task"),
    ] {
        let core = opened(old);

        puts(&core, Some(1), FN_NOW);

        let asked = format!("1 0 {kind}");
        assert_eq!(all(&core), [asked.as_str(), "3 1 code", "2 0 note"]);
    }
}

#[test]
fn on_what_failed_it_goes_under_it() {
    let core = opened("- [?] why?\nlast\n");
    gives(&core, 1);
    ends(&core, None);

    puts(&core, Some(1), FN_NOW);

    assert_eq!(all(&core), ["1 0 question", "3 1 code", "2 0 note"]);
}

#[test]
fn on_what_is_at_work_it_goes_below_it_as_deep() {
    for (old, kind) in [
        ("- [?] why?\nlast\n", "question"),
        ("- [ ] do it\nlast\n", "task"),
    ] {
        let core = opened(old);
        gives(&core, 1);

        puts(&core, Some(1), FN_NOW);

        let asked = format!("1 0 {kind}");
        assert_eq!(all(&core), [asked.as_str(), "3 0 code", "2 0 note"]);
    }
}

#[test]
fn on_what_is_done_or_its_answer_it_goes_below_the_exchange() {
    for at in [1, 3] {
        let core = opened("- [?] why?\nlast\n");
        gives(&core, 1);
        ends(&core, Some("It is so."));

        puts(&core, Some(at), FN_NOW);

        let shown = ["1 0 question", "3 1 answer", "4 0 code", "2 0 note"];
        assert_eq!(all(&core), shown);
    }
}

#[test]
fn on_an_exchange_under_a_note_it_is_as_deep_as_the_question() {
    let core = opened("one\nlast\n");
    let asked = asks(&core, 1);
    core.types(asked, "why?");
    gives(&core, asked);
    ends(&core, Some("It is so."));
    assert_eq!(all(&core), ["1 0 note", "2 1 question", "3 2 answer"]);

    puts(&core, Some(3), FN_NOW);

    assert_eq!(all(&core)[3], "4 1 code");
}

#[test]
fn with_the_cursor_in_no_block_it_goes_to_the_end() {
    for at in [None, Some(77)] {
        let core = opened("one\n- [ ] do it\n");

        puts(&core, at, FN_NOW);

        assert_eq!(all(&core), ["1 0 note", "2 0 task", "3 0 code"]);
    }
}

#[test]
fn a_whole_file_goes_in_too() {
    let core = opened("one\n");

    let request = PutCodeRequest {
        node: None,
        ..of_node(&core, Some(1), FN_NOW)
    };
    let added = put_code(&core.notes, &request).unwrap();

    assert_eq!(all(&core), ["1 0 note", "2 1 code"]);
    assert_eq!(added.block.text, VERSION_A);
}

#[test]
fn notes_that_were_never_opened_get_none() {
    let core = BlocksCore::new();

    let refused = put_code(&core.notes, &of_node(&core, None, FN_NOW));

    let is_right = matches!(
        refused,
        Err(NotesRefusal::Documents(
            DocumentsRefusal::NoSuchDocument { .. }
        ))
    );
    assert!(is_right);
}

// --- One step, and no text twice ---

#[test]
fn one_undo_takes_the_code_out_and_a_redo_brings_it_back() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);

    core.undoes().unwrap();
    assert_eq!(all(&core), ["1 0 note"]);
    assert!(core.undoes().is_err(), "it was one step");

    redo(core.documents(), &notes_document(), Author::Person).unwrap();
    assert_eq!(all(&core), ["1 0 note", "2 1 code"]);
    assert_eq!(core.tasks.core.text(A_PATH), VERSION_A);
}

#[test]
fn the_code_buffer_stays_as_it_is() {
    let core = opened("one\n");
    let before = core.tasks.core.shows();

    puts(&core, Some(1), IMPL_CLOCK);

    assert_eq!(core.tasks.core.shows(), before);
}

#[test]
fn what_is_there_already_is_given_and_nothing_is_added() {
    let core = opened("one\n- [ ] do it\n");
    puts(&core, Some(1), FN_NOW);
    told(core.documents());

    let added = puts(&core, Some(2), FN_NOW);

    assert!(added.was_there);
    assert_eq!(added.block.number.0, 3);
    assert_eq!(all(&core), ["1 0 note", "3 1 code", "2 0 task"]);
    assert!(lists_told(&core).is_empty());
}

/// The `impl` shows the lines of `now`, and a match in them is a place there.
#[test]
fn a_place_in_what_is_there_is_given() {
    let core = opened("one\n");
    puts(&core, Some(1), IMPL_CLOCK);
    let byte = VERSION_A.find("self.time\n").unwrap();
    let version = core.blocks()[1].version.to_string();
    let request = PutCodeRequest {
        byte: Some(ByteInFile {
            version: HexStart::parse(&version).unwrap(),
            byte,
        }),
        ..of_node(&core, Some(1), FN_NOW)
    };

    let added = put_code(&core.notes, &request).unwrap();

    assert_eq!(added.block.number.0, 2);
    assert!(added.block.text[added.at..].starts_with("self.time\n"));
}

/// The fold over it opens, also where another is folded around that.
#[test]
fn code_that_was_folded_away_comes_in_sight() {
    let core = opened("one\n");
    let asked = asks(&core, 1);
    puts(&core, Some(asked), FN_NOW);
    folds(&core, asked);
    folds(&core, 1);
    assert_eq!(in_sight(&core), [1]);
    told(core.documents());

    let added = puts(&core, Some(1), FN_NOW);

    assert_eq!(added.block.number.0, 3);
    assert_eq!(in_sight(&core), [1, 2, 3]);
    let mut in_full = lists_told(&core).concat();
    in_full.sort_unstable();
    assert_eq!(in_full, [1, 2, 3]);
}

#[test]
fn new_code_under_what_is_folded_opens_it() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);
    folds(&core, 1);

    puts(&core, Some(1), FN_AT);

    assert_eq!(in_sight(&core), [1, 2, 3]);
}

#[test]
fn a_part_that_is_shown_is_in_the_way() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);
    told(core.documents());

    let refused = put_code(&core.notes, &of_node(&core, Some(1), IMPL_CLOCK)).unwrap_err();

    assert_eq!(
        refused.text(),
        "a part of it is in the notes already: `fn now(&self) -> SystemTime {`"
    );
    assert_eq!(all(&core), ["1 0 note", "2 1 code"]);
    assert!(lists_told(&core).is_empty());
}

#[test]
fn a_node_that_changed_is_refused() {
    let core = opened("one\n");
    let request = of_node(&core, Some(1), FN_NOW);
    core.tasks
        .core
        .agent_replaces(A_PATH, FN_NOW, "fn now(&self) -> SystemTime { self.at }");

    let refused = put_code(&core.notes, &request).unwrap_err();

    let is_right = matches!(
        refused,
        NotesRefusal::Documents(DocumentsRefusal::Workspace(Refusal::NodeChanged { .. }))
    );
    assert!(is_right, "{refused:?}");
    assert_eq!(all(&core), ["1 0 note"]);
}

// --- Asked about, and after a restart ---

#[test]
fn a_question_on_the_code_goes_under_it() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);

    asks(&core, 2);

    assert_eq!(all(&core), ["1 0 note", "2 1 code", "3 2 question"]);
}

/// A line is typed above the code between the two, and nothing is saved.
#[test]
fn an_agent_is_told_which_code_is_meant_and_where_it_is_now() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);
    let asked = asks(&core, 2);
    core.types(asked, "who calls this?");
    core.tasks.core.type_in(1, 0..0, "    // typed\n");

    gives(&core, asked);

    let told = told_to_the_first(&core);
    let code = "  code, src/platform/adapters/fixed_clock.rs, lines 36 to 38:\n  fn now";
    assert!(told.contains(code), "{told}");
    let question = "    question, which is the one that you are asked:\n    who calls this?\n";
    assert!(told.contains(question), "{told}");
}

#[test]
fn code_that_git_ignores_by_then_is_not_told() {
    let core = opened("one\n");
    puts(&core, Some(1), FN_NOW);
    let asked = asks(&core, 2);
    core.types(asked, "who calls this?");
    core.tasks.core.disk.ignore(A_PATH);

    gives(&core, asked);

    let told = told_to_the_first(&core);
    assert!(!told.contains("fixed_clock"), "{told}");
    assert!(!told.contains("fn now"), "{told}");
    assert!(told.ends_with("The question:\nwho calls this?\n"), "{told}");
}

/// All that the first program was given.
fn told_to_the_first(core: &BlocksCore) -> String {
    core.tasks.programs.started()[0].input.clone()
}

#[test]
fn notes_with_only_code_come_back_after_a_restart() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.tasks.core.disk.write(A_PATH, VERSION_A);
    first.opens();
    puts(&first, None, FN_NOW);
    save_document(first.documents(), &notes_document(), Author::Person).unwrap();

    let next = BlocksCore::not_started(&store);
    next.tasks.core.disk.write(A_PATH, VERSION_A);
    next.starts();
    next.opens();

    assert_eq!(all(&next), ["1 0 code"]);
    assert!(next.shows()[0].contains(FN_NOW));
    assert_eq!(next.on_disk("blocks/1.md"), None);
}

/// An empty note is for what is written there, and code is not.
#[test]
fn an_empty_note_stays_above_the_code() {
    let core = opened("one\n");
    let request = MakeHereRequest {
        at: None,
        what: ANote,
    };
    let empty = make_here(&core.notes, &request).unwrap().block.number.0;

    puts(&core, Some(empty), FN_NOW);
    let task = MakeHereRequest {
        at: Some(BlockNumber(empty)),
        what: ATask,
    };
    make_here(&core.notes, &task).unwrap();

    assert_eq!(all(&core), ["1 0 note", "2 0 task", "3 1 code"]);
}
