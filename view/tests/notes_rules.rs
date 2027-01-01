//! What was sent to an agent and what it answered stays as it is, and goes as one. The notes can be cleared at any time.

mod support;

use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_view::view::View;
use support::TestCore;
use support::two_buffers::{NOTES, TwoBuffers};

/// The note `above`, then `first?` with the answer `It is fixed.`, and the cursor in the note.
fn with_an_answer() -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "above\n- [?] first?\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p j enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is fixed.");
    two.take_the_answer_of_the_task("It is fixed.");
    two.press("g g");
    assert_eq!(two.listed_in_the_notes(), EXCHANGE);
    two
}

const EXCHANGE: [&str; 3] = [
    "0 note: above",
    "0 question done: first?",
    "1 answer: It is fixed.",
];

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

fn cursor(two: &TwoBuffers) -> CursorShape {
    let cursor = two.buffers.frame().cursor;
    cursor.expect("the cursor is in sight").shape
}

/// The core tells that an agent has begun after it has answered the key.
fn has_one_at_work(notes: &View) -> bool {
    let mut roles = notes.blocks().iter().filter_map(|it| it.role.as_deref());
    roles.any(|role| role.state.as_deref() == Some("at_work"))
}

// --- What is kept as it is ---

/// In the question as in the answer. It is below both, and not under the answer, so it stays when they go.
#[test]
fn what_begins_to_type_begins_a_note_below() {
    for place in ["j", "j j"] {
        for key in ["i", "a", "I", "A", "o", "O"] {
            let mut two = with_an_answer();

            two.press(&format!("{place} {key} m i n e escape"));

            let mut listed = EXCHANGE.to_vec();
            listed.push("0 note: mine");
            assert_eq!(two.listed_in_the_notes(), listed, "{place} {key}");
            assert_eq!(two.mode(), Some("normal"));
        }
    }
}

/// The keys are pressed before the core has said anything, and none of them is lost.
#[test]
fn what_is_typed_at_once_is_in_that_note() {
    let mut two = with_an_answer();
    two.press("j j");

    two.press_at_once("i m i n e");
    two.settle();

    assert_eq!(two.listed_in_the_notes()[3], "0 note: mine");
}

#[test]
fn any_other_key_that_would_change_it_says_why_it_does_not() {
    let sent = "this was sent, so it stays as it is: space o writes a note";
    let said = "this is what the agent said, so it stays as it is: space o writes a note";
    for (place, why) in [("j", sent), ("j j", said)] {
        for keys in ["x", "d d", "D", "c w", "> >", "p", "v l d", "V d"] {
            let mut two = with_an_answer();
            two.press("y y");

            two.press(&format!("{place} {keys}"));

            assert_eq!(status(&two), why, "{place} {keys}");
            assert_eq!(two.listed_in_the_notes(), EXCHANGE, "{place} {keys}");
        }
    }
}

/// From the note down into the question. None of it goes, as a half of what was asked for would surprise.
#[test]
fn a_selection_that_reaches_into_it_takes_nothing_out() {
    let mut two = with_an_answer();

    two.press("v j d");

    assert_eq!(two.listed_in_the_notes(), EXCHANGE);
}

/// The note is another block, so nothing of it is joined to the answer.
#[test]
fn a_backspace_at_the_beginning_of_the_note_below_leaves_the_answer() {
    let mut two = with_an_answer();
    two.press("j j i m i n e escape 0 i");

    two.press("backspace");

    assert_eq!(
        two.listed_in_the_notes()[2..],
        ["1 answer: It is fixed.", "0 note: mine"]
    );
}

#[test]
fn the_cursor_is_hollow_there_and_nowhere_else() {
    let mut two = with_an_answer();
    assert_eq!(cursor(&two), CursorShape::Block);

    for key in ["j", "j"] {
        two.press(key);
        assert_eq!(cursor(&two), CursorShape::Hollow);
    }

    two.press("i");
    assert_eq!(cursor(&two), CursorShape::Bar);
    two.press("x escape");
    assert_eq!(cursor(&two), CursorShape::Block);
}

#[test]
fn a_question_is_locked_as_it_is_sent() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "- [?] first?\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p x");
    assert_eq!(two.listed_in_the_notes(), ["0 question open: irst?"]);

    two.press("enter");
    two.take_until(Buffer::Notes, has_one_at_work);
    assert_eq!(cursor(&two), CursorShape::Hollow);

    two.press("x");
    assert_eq!(two.listed_in_the_notes(), ["0 question at_work: irst?"]);
}

/// The core has said that it has the question, and not yet that an agent is at work on it.
#[test]
fn what_is_typed_right_behind_enter_is_in_a_note_below() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "- [?] first?\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p");

    two.press_at_once("enter i m i n e escape");
    two.settle();
    two.take_until(Buffer::Notes, has_one_at_work);

    assert_eq!(
        two.listed_in_the_notes(),
        ["0 question at_work: first?", "0 note: mine"]
    );
}

/// One `d` takes a part of both. The question is sent then, so its part is for good, and that of the note comes back.
#[test]
fn an_undo_brings_back_what_the_same_edit_took_from_a_note() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "above\n- [?] first?\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p l l v j d");
    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: ab", "0 question open: st?"]
    );
    two.press("j enter");
    two.take_until(Buffer::Notes, has_one_at_work);

    two.press("u");
    let undone = ["0 note: above", "0 question at_work: st?"];
    assert_eq!(two.listed_in_the_notes(), undone);

    two.press("ctrl-r");
    let redone = ["0 note: ab", "0 question at_work: st?"];
    assert_eq!(two.listed_in_the_notes(), redone);
}

#[test]
fn it_is_copied_as_any_text() {
    let mut two = with_an_answer();

    two.press("j j y y");

    assert_eq!(two.clipboard.as_deref(), Some("It is fixed.\n"));
}

// --- What goes ---

#[test]
fn space_x_on_either_takes_both_and_u_brings_them_back() {
    for place in ["j", "j j"] {
        let mut two = with_an_answer();

        two.press(&format!("{place} space x"));
        assert_eq!(two.listed_in_the_notes(), ["0 note: above"], "{place}");

        two.press("u");
        assert_eq!(two.listed_in_the_notes(), EXCHANGE, "{place}");
    }
}

#[test]
fn space_x_large_clears_the_notes_and_u_brings_them_back() {
    for keys in ["space X", "v space X"] {
        let mut two = with_an_answer();

        two.press(keys);
        assert!(two.listed_in_the_notes().is_empty(), "{keys}");
        assert!(two.buffers.frame_of(Buffer::Notes).start_page.is_some());
        assert_eq!(two.view(Buffer::Code).blocks().len(), 1, "the code stays");

        two.press("u");
        assert_eq!(two.listed_in_the_notes(), EXCHANGE, "{keys}");
    }
}

#[test]
fn what_an_agent_is_at_work_on_stays_and_that_is_said() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "above\n- [?] first?\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p j enter");
    two.take_until(Buffer::Notes, has_one_at_work);

    for _ in 0..2 {
        two.press("space X");

        assert_eq!(two.listed_in_the_notes(), ["0 question at_work: first?"]);
        assert_eq!(status(&two), "what an agent is at work on stays");
    }
}

/// The question is not in the list, so only the core knows that an agent is at work on it.
#[test]
fn it_is_said_too_where_the_work_is_folded_away() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "above\n- [ ] later\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p space q w h y escape enter");
    two.take_until(Buffer::Notes, has_one_at_work);
    two.press("k tab");
    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: above", "0 task open: later"]
    );

    for _ in 0..2 {
        two.press("space X");

        assert_eq!(two.listed_in_the_notes(), ["0 note: above"]);
        assert_eq!(status(&two), "what an agent is at work on stays");
    }
}

/// A follow-up that the person thinks better of. It stands above the one that was asked before.
#[test]
fn a_backspace_in_an_empty_follow_up_takes_out_that_one_alone() {
    let mut two = with_an_answer();
    two.press("j j space q a n d escape enter");
    two.core.task_agents.connects(1);
    two.core.task_agents.is_done(1, "Yes.");
    two.take_the_answer_of_the_task("Yes.");
    let before = two.listed_in_the_notes();
    assert_eq!(before.len(), 5);

    for leaves in ["backspace", "escape space x"] {
        two.press("g g j j space q");
        assert_eq!(two.listed_in_the_notes().len(), 6);

        two.press(leaves);

        assert_eq!(two.listed_in_the_notes(), before, "{leaves}");
        two.press("escape");
    }
}
