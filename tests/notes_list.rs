//! Where a block goes that a person makes in the notes, and what becomes of an empty one.

mod support;

use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::notes::ToMake::{self, ANote, AQuestion, ATask};
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::{NotesRefusal, main::Notes};
use support::blocks_core::BlocksCore;

const NOTES: &str = "\
one
- [?x1] first?
  First.
- [ ] do it
";

/// The notes `one`, `first?` with its answer, and `do it`, as the blocks 1 to 4.
fn opened() -> BlocksCore {
    let core = BlocksCore::with_old_notes(NOTES);
    core.opens();
    core
}

fn make(notes: &Notes, what: ToMake, at: Option<u64>) -> u64 {
    let at = at.map(BlockNumber);
    let made = make_here(notes, &MakeHereRequest { at, what }).unwrap();
    made.block.number.0
}

/// The blocks in short, each with the first line of its text.
fn shows(core: &BlocksCore) -> Vec<String> {
    let shown = core.shows().into_iter();
    shown.map(|block| block.trim_end().to_string()).collect()
}

#[test]
fn on_a_note_a_question_goes_under_it_and_one_deeper() {
    let core = opened();

    let made = make(&core.notes, AQuestion, Some(1));

    let shown = [
        "note 0 one",
        "question 1",
        "question 0 first?",
        "answer 1 First.",
        "task 0 do it",
    ];
    assert_eq!(shows(&core), shown);
    assert_eq!(core.blocks()[1].number.0, made);
    assert_eq!(core.on_disk("blocks/5.md").as_deref(), Some(""));
}

#[test]
fn on_a_note_it_goes_below_all_that_is_under_the_note() {
    let core = opened();
    let first = make(&core.notes, ATask, Some(1));
    core.types(first, "first");

    make(&core.notes, AQuestion, Some(1));
    make(&core.notes, ANote, Some(1));

    let shown = [
        "note 0 one",
        "task 1 first",
        "question 1",
        "note 0",
        "question 0 first?",
    ];
    assert_eq!(shows(&core)[..5], shown);
}

#[test]
fn on_an_exchange_it_goes_below_the_whole_of_it_at_its_depth() {
    for at in [2, 3] {
        for (what, made) in [
            (AQuestion, "question 0"),
            (ATask, "task 0"),
            (ANote, "note 0"),
        ] {
            let core = opened();

            make(&core.notes, what, Some(at));

            let shown = ["question 0 first?", "answer 1 First.", made, "task 0 do it"];
            assert_eq!(shows(&core)[1..], shown);
        }
    }
}

#[test]
fn with_the_cursor_in_no_block_it_goes_to_the_end() {
    let core = opened();

    make(&core.notes, AQuestion, None);
    make(&core.notes, ANote, Some(77));

    assert_eq!(shows(&core)[3..], ["task 0 do it", "question 0", "note 0"]);
}

/// The question that the answer was below is gone, so the answer is read at the depth of the note above it.
#[test]
fn a_block_is_read_as_at_most_one_deeper_than_the_one_above() {
    let core = opened();
    let deep = make(&core.notes, AQuestion, Some(1));
    core.types(deep, "deep");
    core.takes_out(1);

    // `deep` is the first one now, and is read at depth 0.
    make(&core.notes, ANote, Some(deep));

    assert_eq!(
        shows(&core)[..3],
        ["question 1 deep", "note 0", "question 0 first?"]
    );
}

#[test]
fn an_empty_block_becomes_what_is_made() {
    let core = BlocksCore::new();
    core.opens();

    assert_eq!(make(&core.notes, AQuestion, Some(1)), 1);
    assert_eq!(shows(&core), ["question 0"]);
    assert_eq!(make(&core.notes, ATask, Some(1)), 1);
    assert_eq!(shows(&core), ["task 0"]);
    assert!(core.undoes().is_err());
}

#[test]
fn an_undo_takes_a_made_block_back() {
    let core = opened();
    make(&core.notes, AQuestion, Some(1));

    core.undoes().unwrap();

    assert_eq!(shows(&core).len(), 4);
    assert_eq!(core.on_disk("blocks/5.md").as_deref(), Some(""));
}

#[test]
fn blocks_are_made_in_notes_with_none() {
    let core = BlocksCore::new();
    core.opens();
    core.takes_out(1);

    make(&core.notes, AQuestion, None);

    assert_eq!(shows(&core), ["question 0"]);
}

#[test]
fn nothing_is_made_in_notes_that_were_never_opened() {
    let core = BlocksCore::new();
    let request = MakeHereRequest {
        at: None,
        what: ANote,
    };

    let refused = make_here(&core.notes, &request);

    let is_right = matches!(
        refused,
        Err(NotesRefusal::Documents(
            DocumentsRefusal::NoSuchDocument { .. }
        ))
    );
    assert!(is_right);
    assert_eq!(core.on_disk("blocks/1.md"), None);
}
