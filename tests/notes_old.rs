//! What the notes of an older core become: one file with marks is a list of blocks with roles.

mod support;

use sorcerer_ide::documents::{Asking, AskingState, Begins, PlaceAsked, RoleKind};
use support::blocks_core::BlocksCore;
use support::document_core::file;

fn opened(text: &str) -> BlocksCore {
    let core = BlocksCore::with_old_notes(text);
    core.opens();
    core
}

/// The facts of block `index`, from 0, which is a question or a task.
fn asking(core: &BlocksCore, index: usize) -> Asking {
    match core.blocks().swap_remove(index).role.unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => asking,
        kind => panic!("nobody is asked by {kind:?}"),
    }
}

fn failed(why: &str) -> AskingState {
    AskingState::Failed {
        at: None,
        why: why.to_string(),
    }
}

/// The notes of an older core say neither when nor in which conversation.
fn done() -> AskingState {
    AskingState::Done {
        at: None,
        conversation: None,
    }
}

#[test]
fn each_mark_becomes_a_role() {
    let unknown = || failed("the notes did not say why");
    let marks = [
        ("- [ ] ", "task", AskingState::Open),
        ("- [~3] ", "task", AskingState::Open),
        ("- [x3] ", "task", done()),
        ("- [!3] ", "task", unknown()),
        ("- [?] ", "question", AskingState::Open),
        ("- [?~3] ", "question", AskingState::Open),
        ("- [?x3] ", "question", done()),
        ("- [?!3] ", "question", unknown()),
    ];
    for (mark, kind, state) in marks {
        let core = opened(&format!("{mark}which clock?\n"));

        assert_eq!(core.shows(), [format!("{kind} which clock?\n")], "{mark}");
        let (place, begins) = (None, Begins::Anew);
        let expected = Asking {
            state,
            place,
            begins,
            changed: 0,
            offered: Vec::new(),
            sent: None,
        };
        assert_eq!(asking(&core, 0), expected, "{mark}");
    }
}

#[test]
fn a_line_that_only_looks_marked_stays_text() {
    for line in [
        "- [ ]x",
        "- [~03] x",
        "- [?~] x",
        "- [x] x",
        "- [x+3] x",
        " - [ ] x",
    ] {
        let core = opened(&format!("{line}\n"));

        assert_eq!(core.shows(), [format!("text {line}\n")]);
    }
}

#[test]
fn what_is_below_an_open_line_is_more_of_what_is_asked() {
    let core = opened("- [ ] read it once\n  and in the tests\n    with a clock\n");

    let asked = "task read it once\nand in the tests\n  with a clock\n";
    assert_eq!(core.shows(), [asked]);
}

#[test]
fn what_is_below_a_done_line_is_its_answer() {
    let core =
        opened("- [?x3] which clock?\n  The fixed one.\n  \n  It never moves.\n- [?] why?\n");

    let answer = "answer/1 The fixed one.\n\nIt never moves.\n";
    let shown = ["question which clock?\n", answer, "question why?\n"];
    assert_eq!(core.shows(), shown);
}

#[test]
fn a_failed_line_has_its_last_reason_and_keeps_its_text() {
    let core =
        opened("- [!3] read it once\n  and test it\n  failed: first\n  failed: claude ended\n");

    assert_eq!(core.shows(), ["task read it once\nand test it\n"]);
    assert_eq!(asking(&core, 0).state, failed("claude ended"));
}

#[test]
fn the_place_leaves_the_text() {
    let core = opened("- [?x3] which clock?  @ src/a.rs:35\n- [ ] mail me  @ home\n");

    let shown = ["question which clock?\n", "task mail me  @ home\n"];
    assert_eq!(core.shows(), shown);
    let place = PlaceAsked {
        file: file("src/a.rs"),
        lines: (35, 35),
    };
    assert_eq!(asking(&core, 0).place, Some(place));
    assert_eq!(asking(&core, 1).place, None);
}

#[test]
fn plain_text_around_marks_is_one_note_for_each_stretch() {
    let core = opened("\none\n\ntwo\n\n- [ ] do it\n\n  three\n\n- [?] \n\n");

    let shown = [
        "text one\n\ntwo\n",
        "task do it\n",
        "text   three\n",
        "question ",
    ];
    assert_eq!(core.shows(), shown);
}

#[test]
fn windows_line_ends_and_no_last_one_are_read_as_well() {
    let core = opened("one\r\n- [?x3] which clock?\r\n  The fixed one.");

    let shown = [
        "text one\n",
        "question which clock?\n",
        "answer/2 The fixed one.\n",
    ];
    assert_eq!(core.shows(), shown);
}
