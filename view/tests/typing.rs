//! Typing into the document: what a key sends to the core, what waits for the reply, and where the
//! cursor is after it. Unless a test says otherwise the view shows version A of `fixed_clock.rs`,
//! where line 36 is bytes 1020 to 1037 and its `time` is 1033 to 1037.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireBlockEdit, WireEdit,
    WireMade, WireRefusal,
};
use sorcerer_ide_view::actions::edits::{PlannedEdits, Replaced};
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::selection::Selection;
use sorcerer_ide_view::selections::selection_set::SelectionSet;
use sorcerer_ide_view::view::View;
use support::{
    A_PATH, Desk, VERSION_A, anchor_and_head, block, document, head, lost_block, press, run,
    typed_at, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `z` types two letters, each with an edit of its own.
const TWO_EDITS: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == normal and prompt == closed"
keys."z" = ["insert_text x", "insert_text y"]
"#;

/// Sequences of keys that type, in the text and in the prompt, and one that begins with a key that
/// types nothing.
const SEQUENCES: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
keys."; space z" = "set mode normal"
keys."ctrl-w j" = "set mode normal"
[[layer]]
when = "prompt == open"
keys."j k" = "prompt_cancel"
"#;

// --- What a test does ------------------------------------------------------------------------------

/// The edits that the core was sent on the desk's link, a list for each request.
fn edits_sent(desk: &Desk) -> Vec<Vec<WireBlockEdit>> {
    let seen = desk.link.requests_seen();
    seen.into_iter().filter_map(edits_in).collect()
}

fn edits_in(request: Request) -> Option<Vec<WireBlockEdit>> {
    match request {
        Request::TypeInBlocks { edits, .. } => Some(edits),
        _ => None,
    }
}

/// How often the desk's view asked for the whole document.
fn readings(desk: &Desk) -> usize {
    let seen = desk.link.requests_seen();
    let is_a_reading = |request: &&Request| matches!(request, Request::DocumentText { .. });
    seen.iter().filter(is_a_reading).count()
}

fn line_36(desk: &Desk) -> String {
    desk.text().lines().nth(35).unwrap().to_string()
}

fn cursor_shape(view: &View) -> Option<CursorShape> {
    view.frame().cursor.map(|cursor| cursor.shape)
}

/// A desk that types at the end of line 36 of version A, byte 1037.
fn typing_after_time() -> Desk {
    let mut desk = Desk::on_version_a().at(1036);
    desk.press("i");
    run(&mut desk.view, "move right");
    assert_eq!(head(&desk.view), 1037);
    desk
}

/// `at` of version A renamed to `at_time`, 5 bytes longer, by an agent.
fn agent_renames_at(desk: &Desk) {
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
}

/// `text` typed in another window at the byte `at` of the desk's block, as the desk has it.
fn typed_elsewhere(desk: &Desk, at: usize, text: &str) {
    let typed = typed_at(&desk.view.blocks()[0], at, text);
    let reply = send(&desk.core.protocol, &typed).unwrap();
    assert!(matches!(reply, Reply::Ok(_)), "{reply:?}");
}

/// The next `count` messages on the desk's link, which the view is not given yet.
fn next_ones(desk: &Desk, count: usize) -> Vec<Message> {
    (0..count).map(|_| desk.link.next_soon()).collect()
}

/// Gives the view what is a reply first, and then the pushes, each kind in its order.
fn give_the_reply_first(view: &mut View, messages: Vec<Message>) {
    let (replies, pushes): (Vec<_>, Vec<_>) = messages
        .into_iter()
        .partition(|message| matches!(message, Message::Reply(_)));
    assert_eq!(replies.len(), 1);
    for message in replies.into_iter().chain(pushes) {
        view.take(Input::FromCore(message));
    }
}

/// The version of a text given by hand is its change's number, as [`block`] has 0 for its own.
fn version(number: u64) -> String {
    format!("{number:032}")
}

/// Change `number` of the file of block 1, by a person: `text` put in at the byte `at`.
fn change(number: u64, at: usize, text: &str) -> WireBlockChange {
    WireBlockChange {
        block: 1,
        number,
        old: version(number - 1),
        new: version(number),
        author: "person".to_string(),
        edits: vec![WireEdit {
            range: (at, at),
            text: text.to_string(),
        }],
        lines: (1, 1),
    }
}

/// The reply to typing in block 1 that made the last of `changes`.
fn typed(changes: Vec<WireBlockChange>) -> Input {
    let number = changes.last().unwrap().number;
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Typed {
        group: 1,
        made: vec![WireMade { block: 1, number }],
        changes,
    })))
}

fn pushed(change: WireBlockChange) -> Input {
    Input::FromCore(Message::Push(Push::BlockChanged {
        document: "main".to_string(),
        change,
    }))
}

fn refused(reason: &str) -> Input {
    Input::FromCore(Message::Reply(Reply::Refused(WireRefusal {
        reason: reason.to_string(),
        text: "no.".to_string(),
        now: None,
        files: Vec::new(),
    })))
}

fn text_of_main() -> Request {
    Request::DocumentText {
        document: "main".to_string(),
    }
}

/// Block 1 of one line, `text`, as it is after change `number`.
fn block_after(number: u64, text: &str) -> WireBlock {
    WireBlock {
        version: version(number),
        last_change: number,
        ..block(1, text)
    }
}

/// The one edit the view asks for now: its range and its text.
fn edit_asked(view: &mut View) -> ((usize, usize), String) {
    let request = view.next_request().expect("the view asks nothing now");
    let edits = edits_in(request).expect("the view asks for no edit");
    assert_eq!(edits.len(), 1, "{edits:?}");
    (edits[0].range, edits[0].text.clone())
}

// --- A key that types ------------------------------------------------------------------------------

#[test]
fn typing_goes_into_the_text() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("i n o w");

    assert_eq!(line_36(&desk), "        self.nowtime");
    assert_eq!(anchor_and_head(&desk.view), (1036, 1036));
    assert_eq!(cursor_shape(&desk.view), Some(CursorShape::Bar));

    desk.press("escape");

    assert_eq!(anchor_and_head(&desk.view), (1035, 1035));
    assert_eq!(cursor_shape(&desk.view), Some(CursorShape::Block));
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

#[test]
fn each_character_is_one_request() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("i a b");

    let sent = edits_sent(&desk);
    assert_eq!(sent.len(), 2, "{sent:?}");
    let first = &sent[0][0];
    assert_eq!((first.range, first.text.as_str()), ((1033, 1033), "a"));
    assert_eq!(first.last_change, 0);
    let second = &sent[1][0];
    assert_eq!((second.range, second.text.as_str()), ((1034, 1034), "b"));
    let made = the_change_of_the_first_reply(&desk);
    assert_eq!(
        (&second.version, second.last_change),
        (&made.new, made.number)
    );
    assert_eq!(readings(&desk), 0);
}

fn the_change_of_the_first_reply(desk: &Desk) -> WireBlockChange {
    let change_of = |message: &Message| match message {
        Message::Reply(Reply::Ok(Answer::Typed { changes, .. })) => changes.last().cloned(),
        _ => None,
    };
    let given = desk.link.messages_given();
    given.iter().find_map(change_of).unwrap()
}

#[test]
fn backspace_takes_a_character_or_a_line_end() {
    let mut desk = Desk::on_text("é\r\nb").at(4);

    desk.press("i backspace");
    assert_eq!((desk.text().as_str(), head(&desk.view)), ("éb", 2));

    desk.press("backspace");
    assert_eq!((desk.text().as_str(), head(&desk.view)), ("b", 0));

    desk.press("backspace");
    assert_eq!(desk.text(), "b");
    assert_eq!(edits_sent(&desk).len(), 2);
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn backspace_stops_at_the_start_of_a_block() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\n"), block(2, "b\n")]);

    press(&mut view, "j i backspace");

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
}

#[test]
fn a_tab_is_typed_as_a_tab() {
    let mut desk = Desk::on_text("b\n");

    desk.press("i tab");

    assert_eq!((desk.text().as_str(), head(&desk.view)), ("\tb\n", 1));
}

#[test]
fn typing_in_an_empty_block() {
    let mut desk = Desk::on_text("");
    let frame = desk.view.frame();
    assert!(
        matches!(&frame.rows[..], [Row::Header { .. }, Row::Line { runs, .. }] if runs.is_empty()),
        "{:?}",
        frame.rows
    );
    let cursor = frame.cursor.unwrap();
    assert_eq!((cursor.row, cursor.column), (1, 0));

    desk.press("i x");

    assert_eq!((desk.text().as_str(), head(&desk.view)), ("x", 1));
}

#[test]
fn the_last_character_can_go_and_another_be_typed() {
    let mut desk = Desk::on_text("a");
    desk.press("i");
    run(&mut desk.view, "move right");

    desk.press("backspace");
    assert_eq!((desk.text().as_str(), head(&desk.view)), ("", 0));

    desk.press("b");
    assert_eq!((desk.text().as_str(), head(&desk.view)), ("b", 1));
}

#[test]
fn text_takes_the_place_of_a_selection() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("v e");

    run(&mut desk.view, "insert_text now");
    desk.let_the_reply_come();

    assert_eq!(line_36(&desk), "        self.now");
    assert_eq!(anchor_and_head(&desk.view), (1036, 1036));
    assert_eq!(edits_sent(&desk).len(), 1);
}

/// The text goes in where the selection starts, and each block has an edit of its own.
#[test]
fn text_takes_the_place_of_a_selection_across_two_blocks() {
    let blocks = vec![block(1, "ab\n"), block(2, "cd\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    run(&mut view, "move right");
    run(&mut view, "extend down");

    run(&mut view, "insert_text x");

    let edits = edits_in(view.next_request().unwrap()).unwrap();
    let asked: Vec<_> = edits
        .iter()
        .map(|edit| (edit.block, edit.range, edit.text.as_str()))
        .collect();
    assert_eq!(asked, [(1, (1, 3), "x"), (2, (0, 1), "")]);
}

/// The core refuses edits of one block that overlap, so those that overlap or touch go as one.
#[test]
fn edits_that_overlap_or_touch_are_made_one() {
    let replaced = |block, bytes, text: &str| Replaced {
        block,
        bytes,
        text: text.to_string(),
    };
    let blocks = [block(1, "abcdefgh\n"), block(2, "ij\n")];

    let planned = PlannedEdits::of(
        vec![
            replaced(2, 0..1, ""),
            replaced(1, 3..5, "y"),
            replaced(1, 1..3, "x"),
            replaced(1, 4..6, ""),
            replaced(1, 7..8, "z"),
            replaced(1, 0..0, ""),
        ],
        vec![],
        &blocks,
    );

    let edits: Vec<_> = planned
        .edits
        .iter()
        .map(|edit| (edit.block, edit.range, edit.text.as_str()))
        .collect();
    assert_eq!(
        edits,
        [(1, (1, 6), "xy"), (1, (7, 8), "z"), (2, (0, 1), "")]
    );
}

/// Heads that land on one place are one from then on, or each key would type twice there.
#[test]
fn selections_that_are_the_same_become_one() {
    let at = |byte| Selection::empty_at(Position { block: 1, byte });
    let selections: SelectionSet = [at(3), at(5), at(3), at(5), at(4)].into_iter().collect();

    assert_eq!(
        selections.without_repeats().as_slice(),
        [at(3), at(5), at(4)]
    );
}

/// Line 36 is among the rows, the wheel takes it out, and the next character brings it back.
#[test]
fn the_window_follows_what_is_typed() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("i");
    desk.view.take(Input::Wheel { rows: -100 });
    assert_eq!(desk.view.frame().cursor, None);

    desk.press("a");

    assert!(desk.view.frame().cursor.is_some());
}

#[test]
fn a_count_before_typing_is_dropped() {
    let mut desk = Desk::on_text("ab\n");

    desk.press("3 i x");
    assert_eq!(desk.view.context("count"), Some("none"));
    desk.press("escape");
    assert_eq!(desk.text(), "xab\n");

    // An edit that no typing setting asked for leaves none waiting either.
    let mut desk = Desk::with_mapping(TWO_EDITS, "ab\n");
    desk.press("3 z");
    assert_eq!(desk.view.context("count"), Some("none"));
    assert_eq!(desk.text(), "xyab\n");
}

// --- Where a character types -----------------------------------------------------------------------

#[test]
fn an_unbound_character_types_only_where_it_may() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("q");
    assert_eq!(desk.view.next_request(), None);
    assert_eq!(desk.view.status(), "main  1 block");

    desk.press("i");
    run(&mut desk.view, "ask_action");
    desk.press("q");

    assert_eq!(desk.view.frame().prompt.as_deref(), Some("q"));
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_typing_layer_with_no_mode() {
    let toml = "name = \"plain\"\n[[layer]]\ntyped = \"into_the_text\"\n";
    let mut desk = Desk::with_mapping(toml, "c\n");

    desk.press("a b");

    assert_eq!((desk.text().as_str(), head(&desk.view)), ("abc\n", 2));
}

/// A sequence that comes to nothing loses nothing: what it typed before its last key goes into the
/// text, and that key is looked up as a first one.
#[test]
fn typing_goes_on_after_a_sequence_that_comes_to_nothing() {
    for (keys, text, at, mode) in [
        ("i a j a m", "ajamb\n", 4, "insert"),
        ("i ; space ; x", "; ;xb\n", 4, "insert"),
        ("i j backspace", "b\n", 0, "insert"),
        ("i j escape", "jb\n", 0, "normal"),
    ] {
        let mut desk = Desk::with_mapping(SEQUENCES, "b\n");
        desk.press(keys);
        assert_typed(&desk, text, at, mode);
    }
}

/// A person who leaves typing with `j k` does so all day.
#[test]
fn typing_can_be_left_with_two_keys_that_type() {
    for (keys, text, at) in [
        ("i j k", "b\n", 0),
        ("i a j k", "ab\n", 0),
        ("i j j k", "jb\n", 0),
        ("i j j j k", "jjb\n", 1),
        ("i j a j k", "jab\n", 1),
    ] {
        let mut desk = Desk::with_mapping(SEQUENCES, "b\n");
        desk.press(keys);
        assert_typed(&desk, text, at, "normal");
    }
}

#[test]
fn typing_can_be_left_with_two_keys_while_a_reply_is_held() {
    for (keys, text, at) in [("i a j k", "ab\n", 0), ("i a j j k", "ajb\n", 1)] {
        let mut desk = Desk::with_mapping(SEQUENCES, "b\n");

        desk.press_with_the_reply_held(keys);
        assert_eq!(edits_sent(&desk).len(), 1, "{keys}");
        desk.let_the_reply_come();

        assert_typed(&desk, text, at, "normal");
    }
}

/// The text, the head and the mode are these, and nothing waits for another key.
fn assert_typed(desk: &Desk, text: &str, at: usize, mode: &str) {
    assert_eq!(desk.text(), text);
    assert_eq!(head(&desk.view), at, "{text}");
    assert_eq!(desk.view.context("mode"), Some(mode), "{text}");
    assert_eq!(desk.view.keys_so_far(), "", "{text}");
    assert!(desk.view.settled(), "{text}");
}

#[test]
fn what_an_unfinished_sequence_typed_is_one_edit() {
    let mut desk = Desk::with_mapping(SEQUENCES, "b\n");

    desk.press_with_the_reply_held("i ; space ; x");
    assert_eq!(edits_sent(&desk).len(), 1);
    desk.let_the_reply_come();

    let sent = edits_sent(&desk);
    let texts: Vec<&str> = sent.iter().map(|edits| edits[0].text.as_str()).collect();
    assert_eq!(texts, ["; ", ";", "x"]);
}

#[test]
fn the_prompt_loses_nothing_of_an_unfinished_sequence() {
    let mut desk = Desk::with_mapping(SEQUENCES, "b\n");

    desk.press(": a j a");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("aja"));

    desk.press("j j k");
    assert_eq!(desk.view.frame().prompt, None);
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn an_unfinished_sequence_is_dropped_where_it_typed_nothing() {
    // `ctrl-w` types no character, and nothing in the normal mode does.
    for (keys, mode) in [
        ("i ctrl-w a", "insert"),
        ("g j", "normal"),
        ("y x", "normal"),
        ("y i x", "normal"),
    ] {
        let mut desk = Desk::with_mapping(SEQUENCES, "a\nb\n");
        desk.press(keys);
        assert_eq!(desk.text(), "a\nb\n", "{keys}");
        assert_eq!(head(&desk.view), 0, "{keys}");
        assert_eq!(desk.view.context("mode"), Some(mode), "{keys}");
        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{keys}");
        assert!(edits_sent(&desk).is_empty(), "{keys}");
    }
}

#[test]
fn text_is_typed_from_the_prompt_too() {
    let mut desk = Desk::on_text("b\n");

    desk.press(": i n s e r t _ t e x t space a enter");

    assert_eq!(desk.text(), "ab\n");
    assert_eq!(desk.view.frame().prompt, None);
}

/// A row that has more to do after the prompt's action goes on once that one has its reply.
#[test]
fn a_row_goes_on_after_the_edit_its_prompt_asked_for() {
    let toml = r#"
name = "test"
parent = "vim"
[[layer]]
when = "prompt == open"
keys."tab" = ["prompt_accept", "insert_text y"]
"#;
    let mut desk = Desk::with_mapping(toml, "b\n");

    desk.press(": i n s e r t _ t e x t space x tab");

    assert_eq!(desk.text(), "xyb\n");
}

#[test]
fn an_operator_that_waits_is_only_given_up() {
    let mut desk = Desk::on_version_a().at(1033);

    run(&mut desk.view, "operator copy");
    run(&mut desk.view, "insert_text x");
    run(&mut desk.view, "operator copy");
    run(&mut desk.view, "delete_back");

    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_eq!(desk.view.next_request(), None);
    assert_eq!(desk.view.register(), None);
}

#[test]
fn typing_can_be_left_when_the_text_is_gone() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\n")]);
    press(&mut view, "i");
    view.take(document(vec![lost_block(1)]));
    assert!(view.selections().is_empty());

    press(&mut view, "x");
    assert_eq!(view.next_request(), None);
    press(&mut view, "escape");

    assert_eq!(view.context("mode"), Some("normal"));
}

// --- What waits for the reply ----------------------------------------------------------------------

#[test]
fn keys_wait_for_the_reply_and_run_in_order() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press_with_the_reply_held("i a b c escape");

    assert_eq!(desk.text(), VERSION_A);
    assert_eq!(desk.view.context("mode"), Some("insert"));
    assert_eq!(edits_sent(&desk).len(), 1);
    assert!(!desk.view.settled());

    desk.let_the_reply_come();

    assert_eq!(line_36(&desk), "        self.abctime");
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_eq!(head(&desk.view), 1035);
    assert_eq!(edits_sent(&desk).len(), 3);
}

#[test]
fn a_click_waits_too() {
    let mut desk = Desk::on_text("one\ntwo\n");

    desk.press_with_the_reply_held("i a");
    desk.view.take(Input::Click(Pointer { row: 2, column: 1 }));
    desk.press_with_the_reply_held("b");
    assert_eq!(head(&desk.view), 0);

    desk.let_the_reply_come();

    assert_eq!(desk.text(), "aone\ntbwo\n");
}

/// It is a place in the text that was shown when it was made, and not one in the window.
#[test]
fn a_click_that_waits_stays_on_its_text() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "bcd\n")]);
    press(&mut view, "i a");
    edit_asked(&mut view);
    view.take(on_the_first_line(2));

    view.take(pushed(change(1, 0, "oo")));
    view.take(typed(vec![change(2, 2, "a")]));

    assert_eq!(view.blocks()[0].text, "ooabcd\n");
    assert_eq!(head(&view), "ooabc".len());
}

/// With `j k` bound the `j` of `i a j` waits. A click takes it into the text, where it was typed,
/// and then puts the cursor on what was clicked.
#[test]
fn a_click_in_a_begun_sequence_loses_nothing_it_typed() {
    for (clicked, at) in [
        (on_the_first_line(2), "ajb".len()),
        // Where the cursor is, the text it typed goes before it.
        (on_the_first_line(1), "aj".len()),
        (
            Input::Click(Pointer { row: 2, column: 1 }),
            "ajbcd\ne".len(),
        ),
    ] {
        let mut desk = Desk::with_mapping(SEQUENCES, "bcd\nefg\n");
        desk.press("i a j");
        desk.view.take(clicked);
        desk.let_the_reply_come();
        assert_typed(&desk, "ajbcd\nefg\n", at, "insert");
    }
}

#[test]
fn a_click_in_a_begun_sequence_loses_nothing_while_a_reply_is_held() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\nefg\n");

    desk.press_with_the_reply_held("i a j");
    // The window still shows `bcd`, so this is the `d`.
    desk.view.take(on_the_first_line(2));
    assert_eq!(edits_sent(&desk).len(), 1);
    desk.let_the_reply_come();

    assert_typed(&desk, "ajbcd\nefg\n", "ajbc".len(), "insert");
}

#[test]
fn a_drag_in_a_begun_sequence_loses_nothing_it_typed() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\nefg\n");
    desk.press("i a j");

    desk.view.take(Input::Drag(Pointer { row: 1, column: 3 }));
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "ajbcd\nefg\n");
    assert_eq!(anchor_and_head(&desk.view), ("aj".len(), "ajbc".len()));
    assert_eq!(desk.view.context("mode"), Some("visual"));
}

#[test]
fn an_action_run_by_name_in_a_begun_sequence_loses_nothing_it_typed() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\n");
    desk.press("i a j");
    run(&mut desk.view, "insert_text x");
    desk.let_the_reply_come();
    assert_typed(&desk, "ajxbcd\n", "ajx".len(), "insert");

    desk.press("escape : a j");
    run(&mut desk.view, "insert_text x");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("ajx"));
}

/// The normal mode types nothing, and the wheel and the window's size leave a sequence begun.
#[test]
fn a_begun_sequence_is_dropped_or_kept_as_before_elsewhere() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\n");
    desk.press("g");
    desk.view.take(on_the_first_line(2));
    assert_typed(&desk, "bcd\n", 2, "normal");

    desk.press("i j");
    desk.view.take(Input::Wheel { rows: 1 });
    desk.view.take(Input::Resize { rows: 9 });
    assert_eq!(desk.view.keys_so_far(), "j");
    desk.press("k");
    assert_typed(&desk, "bcd\n", 1, "normal");
}

/// A click on the first line of text, which is below the header.
fn on_the_first_line(column: usize) -> Input {
    Input::Click(Pointer { row: 1, column })
}

#[test]
fn the_wheel_does_not_wait() {
    let mut desk = Desk::on_version_a();
    desk.press_with_the_reply_held("i a");

    desk.view.take(Input::Wheel { rows: 3 });

    assert!(matches!(
        desk.view.frame().rows[0],
        Row::Line { line: 3, .. }
    ));
    assert_eq!(desk.text(), VERSION_A);
}

/// One edit is in flight at a time, so one that the wheel asks for meanwhile is not made.
#[test]
fn a_wheel_that_edits_does_nothing_while_a_row_waits() {
    let toml = "name = \"test\"\nparent = \"vim\"\n[[layer]]\nwheel = \"insert_text w\"\n";
    let mut desk = Desk::with_mapping(toml, "b\n");
    desk.press_with_the_reply_held("i a");

    desk.view.take(Input::Wheel { rows: 1 });
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "ab\n");

    desk.view.take(Input::Wheel { rows: 1 });
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "awb\n");
}

#[test]
fn an_action_run_by_name_waits_as_a_key_does() {
    let mut desk = Desk::on_text("b\n");
    desk.press_with_the_reply_held("i a");

    run(&mut desk.view, "insert_text c");
    assert_eq!(edits_sent(&desk).len(), 1);
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "acb\n");
}

#[test]
fn a_refusal_ends_the_row_and_not_the_queue() {
    let mut desk = Desk::with_mapping(TWO_EDITS, "b\n");

    press(&mut desk.view, "z i q");
    let asked = desk.refuse_what_is_asked("no_such_block", "no.");
    assert_eq!(edits_in(asked).unwrap()[0].text, "x");
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "qb\n");
    assert_eq!(desk.view.context("mode"), Some("insert"));
}

#[test]
fn a_refusal_is_shown_until_the_next_key() {
    let mut desk = Desk::with_mapping(TWO_EDITS, "b\n");

    press(&mut desk.view, "z");
    desk.refuse_what_is_asked("no_such_block", "no.");

    assert!(desk.view.settled());
    assert_eq!(desk.view.status(), "no.");
    assert_eq!(desk.text(), "b\n");

    desk.press("l");
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn a_closed_group_is_asked_again() {
    let mut desk = Desk::with_mapping(TWO_EDITS, "b\n");
    press(&mut desk.view, "z");
    let first = desk.refuse_what_is_asked("group_closed", "closed.");

    assert_eq!(desk.view.status(), "main  1 block");
    let again = desk.view.next_request().unwrap();
    assert!(matches!(again, Request::TypeInBlocks { group: None, .. }));
    assert_eq!(edits_in(again.clone()), edits_in(first));
    desk.link.ask(&again).unwrap();
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "xyb\n");
}

#[test]
fn a_closed_group_is_asked_again_only_once() {
    let mut view = view_of_blocks_with_mapping(TWO_EDITS, vec![block(1, "b\n")]);
    press(&mut view, "z");

    for _ in 0..2 {
        assert_eq!(edit_asked(&mut view), ((0, 0), "x".to_string()));
        view.take(refused("group_closed"));
    }

    assert!(view.settled());
    assert_eq!(view.status(), "no.");

    // The next edit has its own second try.
    press(&mut view, "z");
    edit_asked(&mut view);
    view.take(refused("group_closed"));
    assert_eq!(edit_asked(&mut view), ((0, 0), "x".to_string()));
}

// --- Changes that others make ----------------------------------------------------------------------

#[test]
fn an_agents_change_while_a_key_is_in_flight() {
    let mut desk = typing_after_time();

    agent_renames_at(&desk);
    desk.press_with_the_reply_held("(");
    desk.let_the_reply_come();

    assert_a_bracket_and_a_rename(&desk);
}

/// The reply has the agent's change in it, and the pushes that come later are skipped.
#[test]
fn an_agents_change_can_come_in_the_reply() {
    let mut desk = typing_after_time();

    agent_renames_at(&desk);
    desk.press_with_the_reply_held("(");
    let messages = next_ones(&desk, 3);
    give_the_reply_first(&mut desk.view, messages);

    assert_a_bracket_and_a_rename(&desk);
}

/// Both are in the text once, and the head, 5 bytes on for the rename, is after the `(`.
fn assert_a_bracket_and_a_rename(desk: &Desk) {
    assert_eq!(desk.text().matches("pub fn at_time(").count(), 1);
    assert_eq!(line_36(desk), "        self.time(");
    assert_eq!(head(&desk.view), 1043);
    assert!(desk.view.settled());
    assert_eq!(readings(desk), 0);
}

#[test]
fn an_agents_change_after_a_key() {
    let mut desk = typing_after_time();

    desk.press_with_the_reply_held("s");
    agent_renames_at(&desk);
    desk.let_the_reply_come();
    assert_eq!(head(&desk.view), 1038);
    desk.take_pushes_up_to(2);

    assert_eq!(line_36(&desk), "        self.times");
    assert_eq!(head(&desk.view), 1043);
}

/// Another person's `x` was put at the head first, and the core puts what is typed there after it.
/// An `y` put there later goes after the head.
#[test]
fn a_head_is_after_its_own_text_and_before_that_of_others() {
    for give in [give_the_reply_first, give_in_order] {
        let mut desk = typing_after_time();
        typed_elsewhere(&desk, 1037, "x");
        desk.press_with_the_reply_held("a");
        let messages = next_ones(&desk, 3);
        give(&mut desk.view, messages);
        assert_eq!(line_36(&desk), "        self.timexa");
        assert_eq!(head(&desk.view), 1039);

        typed_elsewhere(&desk, 1039, "y");
        desk.take_pushes_up_to(3);
        assert_eq!(line_36(&desk), "        self.timexay");
        assert_eq!(head(&desk.view), 1039);
        assert_eq!(readings(&desk), 0);
    }
}

fn give_in_order(view: &mut View, messages: Vec<Message>) {
    for message in messages {
        view.take(Input::FromCore(message));
    }
}

/// The version on the disk is not known here, so a push of a person's change would leave a doubt.
#[test]
fn typing_costs_no_reading_of_the_document() {
    let unsaved = WireBlock {
        unsaved: true,
        ..block(1, "b\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![unsaved]);
    press(&mut view, "i a");
    edit_asked(&mut view);

    view.take(typed(vec![change(1, 0, "a")]));
    view.take(pushed(change(1, 0, "a")));

    assert_eq!(view.blocks()[0].text, "ab\n");
    assert!(view.settled());
    assert!(!view.wants_a_moment());
}

/// The copy is at change 0 and the reply starts at change 3.
#[test]
fn a_reply_with_a_gap_has_the_document_read_before_the_row_goes_on() {
    let mut view = view_of_blocks_with_mapping(TWO_EDITS, vec![block(1, "b\n")]);
    press(&mut view, "z l");
    edit_asked(&mut view);

    view.take(typed(vec![change(3, 0, "x")]));
    assert_eq!(view.blocks()[0].text, "b\n");
    assert_eq!(view.next_request(), Some(text_of_main()));
    assert_eq!(view.next_request(), None);

    view.take(document(vec![block_after(3, "xb\n")]));
    assert_eq!(edit_asked(&mut view), ((1, 1), "y".to_string()));
    view.take(typed(vec![change(4, 1, "y")]));

    assert_eq!(view.blocks()[0].text, "xyb\n");
    assert_eq!(head(&view), 2);
    assert!(view.settled());
}

/// Change 2 is pushed and change 1 never was: the reading waits for the reply, and the row for both.
#[test]
fn a_reading_needed_while_a_key_is_in_flight_waits_for_the_reply() {
    let mut view = view_of_blocks_with_mapping(TWO_EDITS, vec![block(1, "b\n")]);
    press(&mut view, "z");
    edit_asked(&mut view);

    view.take(pushed(change(2, 0, "o")));
    assert_eq!(view.next_request(), None);
    view.take(typed(vec![
        change(1, 0, "n"),
        change(2, 0, "o"),
        change(3, 2, "x"),
    ]));

    assert_eq!(view.blocks()[0].text, "onxb\n");
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block_after(3, "onxb\n")]));
    assert_eq!(edit_asked(&mut view), ((3, 3), "y".to_string()));
}

/// A key pressed while the document is being read again is sent once that is done.
#[test]
fn a_key_waits_for_a_reading_that_is_under_way() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "b\n")]);
    view.take(pushed(change(2, 0, "o")));
    assert_eq!(view.next_request(), Some(text_of_main()));

    press(&mut view, "i a c");
    assert_eq!(view.next_request(), None);
    view.take(document(vec![block_after(2, "onb\n")]));

    // It was measured in the text before, and the core follows it to where its place is now.
    assert_eq!(edit_asked(&mut view), ((0, 0), "a".to_string()));
    let own = change(3, 2, "a");
    view.take(typed(vec![change(1, 0, "n"), change(2, 0, "o"), own]));
    assert_eq!(view.blocks()[0].text, "onab\n");
    assert_eq!(edit_asked(&mut view), ((3, 3), "c".to_string()));
}

#[test]
fn a_reading_that_is_refused_ends_the_row_and_not_the_queue() {
    let mut view = view_of_blocks_with_mapping(TWO_EDITS, vec![block(1, "b\n")]);
    press(&mut view, "z i q");
    edit_asked(&mut view);
    view.take(typed(vec![change(3, 0, "x")]));
    assert_eq!(view.next_request(), Some(text_of_main()));

    view.take(refused("closed"));

    assert_eq!(edit_asked(&mut view).1, "q");
}

/// Keys in line behind a refused edit would be planned in a text known to be out of step, so the
/// document is read first. What comes while they wait goes behind them.
#[test]
fn keys_in_line_wait_for_a_reading_that_is_due_after_a_refusal() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "b\n")]);
    press(&mut view, "i a b c");
    edit_asked(&mut view);
    view.take(pushed(change(2, 0, "o")));
    view.take(refused("text_changed"));

    assert_eq!(view.next_request(), Some(text_of_main()));
    press(&mut view, "d");
    run(&mut view, "insert_text e");
    assert_eq!(view.next_request(), None);
    view.take(document(vec![block_after(2, "onb\n")]));

    for (byte, text) in ["b", "c", "d", "e"].into_iter().enumerate() {
        assert_eq!(edit_asked(&mut view), ((byte, byte), text.to_string()));
        view.take(typed(vec![change(byte as u64 + 3, byte, text)]));
    }
    assert_eq!(view.blocks()[0].text, "bcdeonb\n");
    assert!(view.settled());
}

/// The core never does this. If it did, the row would not go on as if its edit were made.
#[test]
fn an_answer_of_another_kind_ends_the_row() {
    let mut view = view_of_blocks_with_mapping(TWO_EDITS, vec![block(1, "b\n")]);
    press(&mut view, "z i q");
    edit_asked(&mut view);

    view.take(document(vec![block(1, "b\n")]));

    assert_eq!(edit_asked(&mut view).1, "q");
}
