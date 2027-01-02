//! A block that is closed to its header. To the cursor it is one row with nothing on it, whatever text it has: no key changes
//! that text, copies it or finds anything in it until the block is open again.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Reply, Request, WireBlock};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, TestCore};

/// Notes made of `old`, with the keys in the first of them.
fn notes_of(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
    let mut two = TwoBuffers::over(core);
    two.press("space p");
    two
}

/// The text `one` and `two`, the closed task `do it`, and the text `three`, with the cursor on `one`.
fn with_a_closed_task() -> TwoBuffers {
    let mut two = notes_of("one\ntwo\n- [ ] do it\nthree\n");
    two.press("j j tab g g");
    assert_eq!(texts(&two), ["one\ntwo", "do it+", "three"]);
    assert_eq!(row_of_the_cursor(&two), 1);
    two
}

/// The text of each block, with a `+` behind it where it is closed.
fn texts(two: &TwoBuffers) -> Vec<String> {
    let in_short = |block: &WireBlock| {
        let closed = block.role.as_ref().unwrap().closed;
        let text = block.text.trim_end_matches('\n');
        format!("{text}{}", if closed { "+" } else { "" })
    };
    let blocks = two.view(Buffer::Notes).blocks().iter();
    blocks.map(in_short).collect()
}

fn frame(two: &TwoBuffers) -> Frame {
    two.buffers.frame_of(Buffer::Notes)
}

fn row_of_the_cursor(two: &TwoBuffers) -> usize {
    frame(two).cursor.expect("the cursor is in sight").row
}

/// The header on the row of the cursor, or `None` where that is a line.
fn header_at_the_cursor(two: &TwoBuffers) -> Option<String> {
    let mut rows = frame(two).rows;
    match rows.swap_remove(row_of_the_cursor(two)) {
        Row::Header { text, .. } => Some(text),
        _ => None,
    }
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// Another window closes block `index` of the notes, from 0.
fn another_window_closes(two: &TwoBuffers, index: usize) {
    let request = Request::CloseBlock {
        document: "notes".to_string(),
        block: two.view(Buffer::Notes).blocks()[index].number,
        closed: true,
    };
    let reply = answer(&two.core.protocol, request);
    assert!(matches!(reply, Reply::Ok(_)), "{reply:?}");
}

// --- The rows ---

#[test]
fn a_closed_block_is_its_header_and_the_cursor_is_on_that() {
    let mut two = notes_of("one\ntwo\n- [ ] do it\n");

    two.press("j $ tab");

    let rows = frame(&two).rows;
    assert!(matches!(&rows[0], Row::Header { text, .. } if text == "text  ▸"));
    assert_eq!(rows[1], Row::Gap);
    assert!(matches!(&rows[2], Row::Header { text, .. } if text == "□ task"));
    assert_eq!(row_of_the_cursor(&two), 0);

    two.press("tab");
    assert_eq!(row_of_the_cursor(&two), 1);
}

#[test]
fn j_and_k_pass_it_as_one_row() {
    let mut two = with_a_closed_task();

    two.press("j j");
    assert_eq!(header_at_the_cursor(&two).as_deref(), Some("□ task  ▸"));
    two.press("j");
    assert_eq!(header_at_the_cursor(&two), None);
    assert_eq!(row_of_the_cursor(&two), 7);

    two.press("k");
    assert_eq!(header_at_the_cursor(&two).as_deref(), Some("□ task  ▸"));
    two.press("k");
    assert_eq!(row_of_the_cursor(&two), 2);
}

#[test]
fn the_first_and_the_last_block_can_be_gone_to_while_they_are_closed() {
    let mut two = with_a_closed_task();
    two.press("tab G tab");

    two.press("g g");
    assert_eq!(header_at_the_cursor(&two).as_deref(), Some("text  ▸"));
    assert_eq!(row_of_the_cursor(&two), 0);
    two.press("G");
    assert_eq!(row_of_the_cursor(&two), 4);
    two.press("k k");
    assert_eq!(row_of_the_cursor(&two), 0);
}

/// The top row of the window is its header, and a click there is on that block and not on the one below.
#[test]
fn a_click_on_its_header_puts_the_cursor_there() {
    let mut two = with_a_closed_task();
    two.press("tab G");

    two.buffers
        .take(Input::Click(Pointer { row: 0, column: 3 }));
    two.settle();

    assert_eq!(row_of_the_cursor(&two), 0);
    assert_eq!(texts(&two), ["one\ntwo+", "do it+", "three"]);
}

// --- Opening it ---

/// The next `enter` gives it.
#[test]
fn enter_opens_it_and_gives_nothing() {
    let mut two = with_a_closed_task();
    two.press("j j");

    two.press("enter");

    assert_eq!(texts(&two), ["one\ntwo", "do it", "three"]);
    assert!(two.core.task_agents.programs.started().is_empty());
    two.press("enter");
    assert_eq!(two.core.task_agents.programs.started().len(), 1);
}

#[test]
fn what_begins_to_type_opens_it_first() {
    for (key, text) in [
        ("i", "xone\ntwo"),
        ("a", "oxne\ntwo"),
        ("I", "xone\ntwo"),
        ("A", "onex\ntwo"),
        ("o", "one\nx\ntwo"),
        ("O", "x\none\ntwo"),
    ] {
        let mut two = notes_of("one\ntwo\n");
        two.press("tab");

        two.press_at_once(&format!("{key} x escape"));
        two.settle();

        assert_eq!(texts(&two), [text], "{key}");
        assert_eq!(two.mode(), Some("normal"), "{key}");
    }
}

/// Nobody types in an answer, so the key makes a text below, as it does where the answer is open.
#[test]
fn in_a_closed_answer_it_begins_a_text_below() {
    for key in ["i", "a", "o"] {
        let mut two = notes_of("- [?] why\n");
        two.press("enter");
        two.core.task_agents.connects(0);
        two.core.task_agents.is_done(0, "so");
        two.take_the_answer_of_the_task("so");
        two.press("j tab");

        two.press(&format!("{key} m i n e escape"));

        assert_eq!(texts(&two), ["why", "so+", "mine"], "{key}");
    }
}

// --- Nothing in it is changed, copied or found ---

#[test]
fn no_key_changes_it_and_it_is_said_why() {
    for keys in ["x", "d d", "D", "c w", "> >", "p", "v d", "V d"] {
        let mut two = with_a_closed_task();
        two.press("y y j j");

        two.press(keys);

        assert_eq!(texts(&two), ["one\ntwo", "do it+", "three"], "{keys}");
        assert_eq!(header_at_the_cursor(&two).as_deref(), Some("□ task  ▸"));
        two.press("escape");
        assert_eq!(two.mode(), Some("normal"), "{keys}");
    }

    let mut two = with_a_closed_task();
    two.press("y y j j p");
    assert_eq!(status(&two), "it is closed: tab opens it");
}

/// Selected with the lines around it, it stays as it is, and those go.
#[test]
fn what_is_selected_around_it_goes_and_it_stays() {
    for keys in ["V G", "v G $"] {
        let mut two = with_a_closed_task();

        two.press(&format!("{keys} d"));

        let left = texts(&two);
        assert!(left.contains(&"do it+".to_string()), "{keys}: {left:?}");
        assert!(!left.join(" ").contains("three"), "{keys}: {left:?}");
        two.press("u");
        assert_eq!(texts(&two), ["one\ntwo", "do it+", "three"], "{keys}");
    }
}

#[test]
fn a_copy_over_it_has_nothing_of_it() {
    for keys in ["V G y", "v G $ y", "j j y y"] {
        let mut two = with_a_closed_task();

        two.press(keys);
        two.press("g g P");

        let first = texts(&two).swap_remove(0);
        assert!(!first.contains("do it"), "{keys}: {first}");
    }
}

#[test]
fn what_is_pasted_beside_it_is_beside_it() {
    let mut two = with_a_closed_task();

    two.press("j y y p");

    assert_eq!(texts(&two), ["one\ntwo\ntwo", "do it+", "three"]);
}

#[test]
fn a_search_finds_nothing_in_it() {
    let mut two = with_a_closed_task();

    two.press("/ i t enter");

    assert_eq!(texts(&two)[1], "do it+");
    assert_eq!(row_of_the_cursor(&two), 1);

    two.press("escape j j tab g g / i t enter");
    assert_eq!(row_of_the_cursor(&two), 5);
}

// --- What others do to it ---

/// The letters were typed for the text that was open, and go into no other.
#[test]
fn letters_on_their_way_go_into_no_other_block() {
    let mut two = notes_of("one\ntwo\n- [ ] do it\n");
    two.press("i");

    another_window_closes(&two, 0);
    two.press_at_once("x y z");
    two.settle();
    two.take_what_has_come();
    two.press("escape");

    let first = texts(&two).swap_remove(0);
    let others = first.replace(['x', 'y', 'z', '+'], "");
    assert_eq!(others, "one\ntwo");
    assert_eq!(texts(&two)[1], "do it");
    assert!(frame(&two).cursor.is_some());
}

#[test]
fn a_block_that_another_window_closes_keeps_the_cursor_on_its_header() {
    let mut two = with_a_closed_task();
    two.press("j");

    another_window_closes(&two, 0);
    two.take_what_has_come();

    assert_eq!(header_at_the_cursor(&two).as_deref(), Some("text  ▸"));
}

/// What its header says is so, and what is shown once it is open is the text as it is.
#[test]
fn closed_code_follows_its_file() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a wish\n");
    core.read_the_repository();
    let mut two = TwoBuffers::over(core);
    two.press("space p space a n o w enter tab");
    let header = header_at_the_cursor(&two).unwrap();
    assert!(
        header.ends_with("fn now(&self) -> SystemTime {  ▸"),
        "{header}"
    );

    two.core
        .agent_replaces(A_PATH, "self.time", "self.time.later()");
    two.core.wait_until_all_is_told_of(A_PATH);
    two.take_what_has_come();
    let header = header_at_the_cursor(&two).unwrap();
    assert!(header.ends_with("  unsaved  ▸"), "{header}");

    two.press("tab");
    assert!(texts(&two)[1].contains("self.time.later()"));
}

#[test]
fn of_closed_code_whose_file_is_gone_the_header_says_so() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a wish\n");
    core.read_the_repository();
    let mut two = TwoBuffers::over(core);
    two.press("space p space a n o w enter tab");

    two.core.disk.delete(A_PATH);
    two.core.disk.tell_something_changed();
    two.take_until(Buffer::Notes, |view| view.blocks()[1].state == "lost");

    let header = header_at_the_cursor(&two).unwrap();
    assert!(header.contains("lost") && header.ends_with('▸'), "{header}");
    let last_text = texts(&two)[1].clone();
    two.press("tab");
    assert_eq!(format!("{}+", texts(&two)[1]), last_text);
    assert!(last_text.contains("self.time"));
}
