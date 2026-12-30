//! A sequence of keys that has begun where a person types: what it typed is shown at the cursor at once, as
//! an open composition is, and goes into the text only when the next key says so.

mod support;

use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use support::asked::edits_sent;
use support::keys::{agent_renames_at, assert_typed};
use support::{Desk, VERSION_A, head};

/// `j k` is bound where a person types, as the maintainer has it.
const J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

/// A sequence of three keys where a person types, and one of two in the prompt.
const LONGER: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k l" = ["move left", "set mode normal"]
keys."ctrl-w j" = "move down"
[[layer]]
when = "prompt == open"
keys."j k" = "prompt_cancel"
"#;

fn shown(desk: &Desk) -> Option<String> {
    desk.view.frame().typed_so_far
}

fn text_of_rows(desk: &Desk) -> String {
    let mut text = String::new();
    for row in desk.view.frame().rows {
        if let Row::Line { runs, .. } = row {
            text.extend(runs.iter().map(|run| run.text.as_str()));
        }
    }
    text
}

fn texts_sent(desk: &Desk) -> Vec<String> {
    let edits = edits_sent(desk).into_iter().flatten();
    edits.map(|edit| edit.text).collect()
}

// --- In the text -----------------------------------------------------------------------------------

#[test]
fn it_is_shown_and_not_sent() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i a");
    let cursor = desk.view.frame().cursor;
    desk.press("j");

    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert!(desk.view.next_request().is_none());
    assert_eq!(texts_sent(&desk), ["a"]);
    assert_eq!(desk.text(), "aone\n");
    assert_eq!(text_of_rows(&desk), "aone");
    assert_eq!(desk.view.frame().cursor, cursor);
}

#[test]
fn it_is_no_change() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j");

    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert!(!desk.view.blocks()[0].unsaved);
    desk.press("k");
    assert!(desk.view.recorded_change().is_none());
    desk.press("u");
    assert_eq!(desk.text(), "one\n");
}

/// The window would tell the system that text is marked, and the `k` would go there.
#[test]
fn it_is_no_composition() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j");

    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert_eq!(desk.view.composition(), None);
    assert_eq!(desk.view.frame().composition, None);
}

#[test]
fn the_key_that_ends_the_sequence_takes_it_away() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i a j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("k");

    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "aone\n", 0, "normal");
    assert_eq!(texts_sent(&desk), ["a"]);
}

#[test]
fn another_letter_makes_it_text() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i a j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("b");

    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "ajbone\n", "ajb".len(), "insert");
    assert_eq!(texts_sent(&desk), ["a", "j", "b"]);
}

#[test]
fn the_same_letter_again_begins_anew() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j j");
    assert_eq!(desk.text(), "jone\n");
    assert_eq!(shown(&desk).as_deref(), Some("j"));

    desk.press("k");
    assert_typed(&desk, "jone\n", 0, "normal");
}

#[test]
fn escape_makes_it_text_and_leaves_typing() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i a j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("escape");

    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "ajone\n", "a".len(), "normal");
}

#[test]
fn a_click_makes_it_text_and_is_taken() {
    let mut desk = Desk::with_mapping(J_K, "one\ntwo\n");
    desk.press("i j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    // On the `e`, which stays the place when the `j` goes in before it.
    desk.view.take(Input::Click(Pointer { row: 1, column: 2 }));
    desk.let_the_reply_come();

    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "jone\ntwo\n", "jon".len(), "insert");
}

#[test]
fn a_dead_key_makes_it_text_and_is_shown_alone() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.view.take(Input::Composing("´".to_string()));
    for reply_has_come in [false, true] {
        if reply_has_come {
            desk.let_the_reply_come();
        }
        let frame = desk.view.frame();
        let composed = frame.composition.map(|open| open.text);
        assert_eq!(composed.as_deref(), Some("´"));
        assert_eq!(frame.typed_so_far, None);
    }

    desk.view.take(Input::Composed("é".to_string()));
    desk.let_the_reply_come();
    assert_typed(&desk, "jéone\n", "jé".len(), "insert");
}

#[test]
fn a_sequence_of_three_keys_shows_both_letters() {
    let mut desk = Desk::with_mapping(LONGER, "one\n");
    desk.press("i j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("k");
    assert_eq!(shown(&desk).as_deref(), Some("jk"));
    desk.press("x");
    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "jkxone\n", "jkx".len(), "insert");

    desk.press("j k");
    assert_eq!(shown(&desk).as_deref(), Some("jk"));
    desk.press("l");
    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "jkxone\n", "jk".len(), "normal");
}

// --- In the prompt, and where nothing is typed ------------------------------------------------------

#[test]
fn it_is_shown_in_the_prompt() {
    let mut desk = Desk::with_mapping(LONGER, "one\n");
    desk.press(": m j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("m"));
    desk.press("o");
    assert_eq!(shown(&desk), None);
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("mjo"));

    desk.press("j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("k");
    assert_eq!(shown(&desk), None);
    assert_eq!(desk.view.frame().prompt, None);
}

#[test]
fn in_the_lists_prompt_j_k_ends_it_where_it_is_bound() {
    let mut desk = Desk::with_mapping(LONGER, "one\n");
    desk.press("space a c j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("c"));
    desk.press("o");
    assert_eq!(shown(&desk), None);
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("cjo"));
    assert!(desk.view.frame().choices.is_some());

    desk.press("j k");
    assert_eq!(shown(&desk), None);
    assert_eq!(desk.view.frame().choices, None);
    assert_eq!(desk.view.frame().prompt, None);
}

#[test]
fn in_the_lists_prompt_j_k_is_typed_where_it_is_not_bound() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("space a j k");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("jk"));
    assert!(desk.view.frame().choices.is_some());
}

/// A `j` that waits for the next key is typed before that key chooses a row or goes back.
#[test]
fn a_begun_j_goes_into_the_lists_line_before_the_key_after_it() {
    let mut desk = Desk::with_mapping(LONGER, "one\n");
    desk.core.disk.write("src/two.j", "two\n");
    desk.core.read_the_repository();
    desk.press("space f t x t j backspace");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("txt"));
    desk.press("backspace backspace backspace t w o j enter");
    assert_eq!(desk.view.frame().choices, None);
    assert!(
        desk.view
            .blocks()
            .iter()
            .any(|block| block.file == "src/two.j")
    );
}

#[test]
fn nothing_is_shown_where_typed_text_goes_nowhere() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    for begins in ["g", "d", "f"] {
        desk.press(begins);
        assert_eq!(shown(&desk), None, "{begins}");
        desk.press("escape");
    }
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_key_that_types_nothing_shows_nothing() {
    let mut desk = Desk::with_mapping(LONGER, "one\n");
    desk.press("i ctrl-w");
    assert_eq!(desk.view.pending_keys(), "ctrl-w");
    assert_eq!(shown(&desk), None);
}

// --- While others change things ---------------------------------------------------------------------

#[test]
fn it_stays_at_its_place_when_an_agent_edits_above() {
    let mut desk = Desk::with_mapping(J_K, VERSION_A).at(1036);
    desk.press("i j");
    agent_renames_at(&desk);
    desk.take_pushes_up_to(1);

    // It goes before the `e` of `time`, which is 5 bytes on.
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert_eq!(head(&desk.view), 1036 + 5);
    desk.press("x");
    let line = desk.text().lines().nth(35).unwrap().to_string();
    assert_eq!(line, "        self.timjxe");
}

/// What the `j` in line will do is not known before its turn.
#[test]
fn a_key_in_line_shows_nothing_before_its_turn() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a j");
    assert_eq!(shown(&desk), None);

    desk.let_the_reply_come();
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    assert_eq!(desk.text(), "aone\n");
}

/// With the core gone nothing goes into the text, so nothing is shown as if it would. The sequence goes on
/// waiting, and is shown again once the document has come.
#[test]
fn it_is_not_shown_while_the_connection_is_closed() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j");
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.lose_the_connection();
    assert_eq!(shown(&desk), None);

    desk.connect_again();
    assert_eq!(shown(&desk).as_deref(), Some("j"));
    desk.press("x");
    assert_typed(&desk, "jxone\n", "jx".len(), "insert");
}
