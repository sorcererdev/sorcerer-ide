//! A composition: text that is not typed yet, such as a dead key's accent. The view holds it and the
//! frame carries it apart from the rows. When it ends it is one edit, as typed text is.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WirePlace};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use support::asked::edits_sent;
use support::keys::{agent_renames_at, assert_typed};
use support::{Desk, SYSTEM_CLOCK_PATH, head};

/// `j k` is bound where a person types, as the maintainer has it.
const SEQUENCES: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

fn composing(desk: &mut Desk, text: &str) {
    desk.view.take(Input::Composing(text.to_string()));
}

fn composed(desk: &mut Desk, text: &str) {
    desk.view.take(Input::Composed(text.to_string()));
    desk.let_the_reply_come();
}

fn shown_composition(desk: &Desk) -> Option<String> {
    desk.view.frame().composition.map(|shown| shown.text)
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

#[test]
fn a_composition_is_one_edit() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");
    composed(&mut desk, "é");

    assert_typed(&desk, "éone\n", "é".len(), "insert");
    let sent = edits_sent(&desk);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0][0].text, "é");
    assert_eq!(shown_composition(&desk), None);

    desk.press("escape u");
    assert_eq!(desk.text(), "one\n");
}

#[test]
fn it_joins_the_open_change() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i a");
    composed(&mut desk, "é");
    desk.press("b escape u");
    assert_eq!(desk.text(), "one\n");
}

#[test]
fn nothing_is_sent_while_it_is_open() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");

    assert!(desk.view.next_request().is_none());
    assert_eq!(shown_composition(&desk).as_deref(), Some("´"));
    assert_eq!(desk.text(), "one\n");
    assert!(!text_of_rows(&desk).contains('´'));
    assert!(edits_sent(&desk).is_empty());

    composing(&mut desk, "´´");
    assert_eq!(shown_composition(&desk).as_deref(), Some("´´"));
}

#[test]
fn it_is_given_up_with_no_text() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");
    composing(&mut desk, "");
    assert_eq!(shown_composition(&desk), None);

    composing(&mut desk, "´");
    composed(&mut desk, "");
    assert_eq!(shown_composition(&desk), None);
    assert_typed(&desk, "one\n", 0, "insert");
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_key_meanwhile_does_nothing() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");
    desk.press("a escape");

    assert!(desk.view.next_request().is_none());
    assert_eq!(desk.view.context("mode"), Some("insert"));
    assert_eq!(shown_composition(&desk).as_deref(), Some("´"));
    composed(&mut desk, "é");
    assert_typed(&desk, "éone\n", "é".len(), "insert");
}

#[test]
fn a_click_gives_it_up_and_is_taken() {
    let mut desk = Desk::on_text("one\ntwo\n");
    desk.press("i");
    composing(&mut desk, "´");
    desk.view.take(Input::Click(Pointer { row: 2, column: 1 }));
    desk.let_the_reply_come();

    assert_eq!(shown_composition(&desk), None);
    assert_eq!(head(&desk.view), "one\nt".len());
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_drag_gives_it_up_and_is_taken() {
    let mut desk = Desk::on_text("one\ntwo\n");
    desk.press("i");
    composing(&mut desk, "´");
    desk.view.take(Input::Drag(Pointer { row: 2, column: 1 }));
    desk.let_the_reply_come();

    assert_eq!(shown_composition(&desk), None);
    assert_eq!(head(&desk.view), "one\nt".len());
}

#[test]
fn an_agent_edits_above_meanwhile() {
    let mut desk = Desk::on_version_a().at(1036);
    desk.press("i");
    desk.view.take(Input::Composing("´".to_string()));
    agent_renames_at(&desk);
    desk.take_pushes_up_to(1);
    composed(&mut desk, "é");

    // The `é` goes before the `e` of `time`, which is 5 bytes on.
    let line = desk.text().lines().nth(35).unwrap().to_string();
    assert_eq!(line, "        self.timée");
    assert_eq!(head(&desk.view), 1036 + 5 + "é".len());
}

#[test]
fn a_composition_that_ends_while_a_row_waits_joins_the_line() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a");
    desk.view.take(Input::Composed("é".to_string()));
    desk.view.take(Input::Composed("è".to_string()));
    desk.let_the_reply_come();

    assert_typed(&desk, "aéèone\n", "aéè".len(), "insert");
}

/// The system clock's file added to `main` by another client, below the desk's block.
fn system_clock_added_elsewhere(desk: &Desk) {
    let file = SYSTEM_CLOCK_PATH.to_string();
    let own_node = Request::Nodes {
        file: file.clone(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let Ok(Reply::Ok(Answer::Nodes(nodes))) = send(&desk.core.protocol, &own_node) else {
        panic!("expected the file's own node");
    };
    let add = Request::AddBlock {
        document: "main".to_string(),
        file,
        node: nodes[0].node.clone(),
        place: WirePlace::Bottom,
    };
    let added = send(&desk.core.protocol, &add).unwrap();
    assert!(matches!(added, Reply::Ok(Answer::BlockAdded { .. })));
}

/// The list changes while the reply to `a` is on its way, `b` is in line behind it and an accent is open.
#[test]
fn a_block_added_elsewhere_costs_no_key_and_no_composition() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a b");
    desk.view.take(Input::Composing("´".to_string()));
    system_clock_added_elsewhere(&desk);
    desk.let_the_reply_come();

    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(shown_composition(&desk).as_deref(), Some("´"));
    composed(&mut desk, "é");
    assert_typed(&desk, "abéone\n", "abé".len(), "insert");
}

#[test]
fn it_goes_to_the_prompt() {
    let mut desk = Desk::on_text("one\n");
    desk.press(":");
    composing(&mut desk, "´");
    assert_eq!(
        desk.view.frame().composition.map(|c| c.text).as_deref(),
        Some("´")
    );
    composed(&mut desk, "é");

    assert_eq!(desk.view.frame().prompt.as_deref(), Some("é"));
    assert_eq!(shown_composition(&desk), None);
    assert!(edits_sent(&desk).is_empty());
    assert_eq!(desk.text(), "one\n");
}

#[test]
fn where_nothing_is_typed() {
    let mut desk = Desk::on_text("one\n");
    assert!(!desk.view.takes_typed_text());
    composing(&mut desk, "´");
    assert_eq!(shown_composition(&desk), None);
    composed(&mut desk, "é");
    assert_typed(&desk, "one\n", 0, "normal");
    assert!(edits_sent(&desk).is_empty());

    desk.press("i");
    assert!(desk.view.takes_typed_text());
    desk.press("escape :");
    assert!(desk.view.takes_typed_text());
    desk.press("escape");
    assert!(!desk.view.takes_typed_text());
}

#[test]
fn a_composition_is_repeated() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composed(&mut desk, "é");
    desk.press("escape .");
    assert_eq!(desk.text(), "ééone\n");
}

#[test]
fn a_begun_sequence_is_taken_in_first() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\n");
    desk.press("i j");
    assert_eq!(desk.view.keys_so_far(), "j");
    composing(&mut desk, "´");
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "jbcd\n");
    assert_eq!(desk.view.keys_so_far(), "");
    assert_eq!(shown_composition(&desk).as_deref(), Some("´"));

    composed(&mut desk, "é");
    assert_typed(&desk, "jébcd\n", "jé".len(), "insert");
}

#[test]
fn a_closed_connection_gives_it_up() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");
    desk.lose_the_connection();

    assert_eq!(shown_composition(&desk), None);
    assert!(desk.view.takes_typed_text());
    composing(&mut desk, "´");
    assert_eq!(shown_composition(&desk), None);
}

#[test]
fn the_line_at_the_head() {
    let mut desk = Desk::on_text("one\n\nétoile\n");
    assert_eq!(desk.view.line_at_the_head(), Some(("one".to_string(), 0)));
    desk.press("l");
    assert_eq!(desk.view.line_at_the_head(), Some(("one".to_string(), 1)));
    desk.press("j");
    assert_eq!(desk.view.line_at_the_head(), Some((String::new(), 0)));
    // The cursor keeps its column: the `t`, after the two bytes of `é`.
    desk.press("j");
    assert_eq!(
        desk.view.line_at_the_head(),
        Some(("étoile".to_string(), "é".len()))
    );
}

#[test]
fn the_line_at_the_head_with_no_cursor() {
    let view = support::view_of_blocks_with_mapping(
        "name = \"test\"\nparent = \"vim\"\n",
        vec![support::lost_block(1)],
    );
    assert_eq!(view.line_at_the_head(), None);
}

/// While the prompt is open it speaks of the prompt's line, with the end of it as the place, so that a
/// composition can be made there.
#[test]
fn the_line_at_the_head_in_the_prompt() {
    let mut desk = Desk::on_text("one\n");
    desk.press(": m");
    assert_eq!(desk.view.line_at_the_head(), Some(("m".to_string(), 1)));
    composed(&mut desk, "é");
    assert_eq!(
        desk.view.line_at_the_head(),
        Some(("mé".to_string(), "mé".len()))
    );
}
