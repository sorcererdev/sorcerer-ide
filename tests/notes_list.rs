//! Where a block goes that a person makes in the notes, and what becomes of an empty one.

mod support;

use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::notes::ToMake::{self, AQuestion, ATask, AText};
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
fn on_a_text_it_goes_right_below() {
    let core = opened();

    let made = make(&core.notes, AQuestion, Some(1));

    let shown = [
        "text one",
        "question",
        "question first?",
        "answer/2 First.",
        "task do it",
    ];
    assert_eq!(shows(&core), shown);
    assert_eq!(core.blocks()[1].number.0, made);
    assert_eq!(core.on_disk("blocks/5.md").as_deref(), Some(""));
}

/// Nothing says that the first one is of the text, so the next one goes where the first did.
#[test]
fn the_next_one_on_a_text_goes_above_the_one_before() {
    let core = opened();
    let first = make(&core.notes, ATask, Some(1));
    core.types(first, "first");

    make(&core.notes, AText, Some(1));

    let shown = ["text one", "text", "task first", "question first?"];
    assert_eq!(shows(&core)[..4], shown);
}

#[test]
fn on_an_exchange_it_goes_below_the_whole_of_it() {
    for at in [2, 3] {
        for (what, made) in [(AQuestion, "question"), (ATask, "task"), (AText, "text")] {
            let core = opened();

            make(&core.notes, what, Some(at));

            let shown = ["question first?", "answer/2 First.", made, "task do it"];
            assert_eq!(shows(&core)[1..], shown);
        }
    }
}

#[test]
fn with_the_cursor_in_no_block_it_goes_to_the_end() {
    let core = opened();

    make(&core.notes, AQuestion, None);
    make(&core.notes, AText, Some(77));

    assert_eq!(shows(&core)[3..], ["task do it", "question", "text"]);
}

#[test]
fn an_empty_block_becomes_what_is_made() {
    let core = BlocksCore::new();
    core.opens();
    make(&core.notes, AText, None);

    assert_eq!(make(&core.notes, AQuestion, Some(1)), 1);
    assert_eq!(shows(&core), ["question"]);
    assert_eq!(make(&core.notes, ATask, Some(1)), 1);
    assert_eq!(shows(&core), ["task"]);
    // The one step is that of the text: what it became since is none.
    core.undoes().unwrap();
    assert!(shows(&core).is_empty());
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

    make(&core.notes, AQuestion, None);
    assert_eq!(shows(&core), ["question"]);

    core.takes_out(1);
    make(&core.notes, ATask, None);
    assert_eq!(shows(&core), ["task"]);
}

#[test]
fn nothing_is_made_in_notes_that_were_never_opened() {
    let core = BlocksCore::new();
    let request = MakeHereRequest {
        at: None,
        what: AText,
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
