//! A composition and a row that waits for the core: the composition may be open meanwhile, and the text it
//! ends with is judged in its turn, as a key is. Each case is run with the reply held back and with it
//! taken at once.

mod support;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use support::by_hand::{change, pushed, text_of_main};
use support::keys::assert_typed;
use support::{Desk, block, document, lost_block, press, view_of_blocks_with_mapping};

/// `j k` is bound where a person types, as the maintainer has it.
const SEQUENCES: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// Where a reply is held back or taken at once.
#[derive(Clone, Copy, Debug)]
enum Reply {
    Held,
    AtOnce,
}

const BOTH: [Reply; 2] = [Reply::Held, Reply::AtOnce];

/// Presses `keys`; with the reply held, the first of them is sent and not answered.
fn press_keys(desk: &mut Desk, keys: &str, reply: Reply) {
    match reply {
        Reply::Held => desk.press_with_the_reply_held(keys),
        Reply::AtOnce => desk.press(keys),
    }
}

fn composing(desk: &mut Desk, text: &str) {
    desk.view.take(Input::Composing(text.to_string()));
}

fn composed(desk: &mut Desk, text: &str) {
    desk.view.take(Input::Composed(text.to_string()));
}

fn shown(desk: &Desk) -> Option<String> {
    desk.view.frame().composition.map(|shown| shown.text)
}

// --- Composed is judged in its turn ----------------------------------------------------------------

/// `o` sets the typing mode only after its reply, and the `é` is typed in it, before the `x`.
#[test]
fn text_composed_after_o_is_typed_when_its_turn_comes() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one\n");
        press_keys(&mut desk, "o", reply);
        composed(&mut desk, "é");
        press_keys(&mut desk, "x", reply);
        desk.let_the_reply_come();
        assert_eq!(desk.text(), "one\néx\n", "{reply:?}");
    }
}

#[test]
fn text_composed_after_c_w_is_typed_when_its_turn_comes() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one two\n");
        press_keys(&mut desk, "c w", reply);
        composed(&mut desk, "é");
        press_keys(&mut desk, "x", reply);
        desk.let_the_reply_come();
        assert_eq!(desk.text(), "éx two\n", "{reply:?}");
    }
}

#[test]
fn text_composed_after_x_i_is_typed_when_its_turn_comes() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one\n");
        press_keys(&mut desk, "x i", reply);
        composed(&mut desk, "é");
        desk.let_the_reply_come();
        assert_eq!(desk.text(), "éne\n", "{reply:?}");
    }
}

/// An `escape` in line leaves the typing mode before the `é` has its turn: it types nothing.
#[test]
fn text_composed_after_an_escape_in_line_types_nothing() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one\n");
        desk.press("i");
        press_keys(&mut desk, "a escape", reply);
        composed(&mut desk, "é");
        desk.let_the_reply_come();
        assert_typed(&desk, "aone\n", 0, "normal");
        assert!(desk.view.frame().composition.is_none());
    }
}

// --- A composition is open while a row waits -------------------------------------------------------

#[test]
fn a_composition_is_open_while_a_letter_waits_for_its_reply() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one\n");
        desk.press("i");
        press_keys(&mut desk, "a", reply);
        composing(&mut desk, "´");
        assert_eq!(shown(&desk).as_deref(), Some("´"), "{reply:?}");

        press_keys(&mut desk, "e", reply);
        composed(&mut desk, "é");
        desk.let_the_reply_come();
        assert_eq!(desk.text(), "aéone\n", "{reply:?}");
        assert_eq!(shown(&desk), None);
    }
}

#[test]
fn a_second_update_before_the_reply_to_a_begun_sequence_keeps_it_open() {
    for reply in BOTH {
        let mut desk = Desk::with_mapping(SEQUENCES, "bcd\n");
        desk.press("i j");
        composing(&mut desk, "´");
        if let Reply::AtOnce = reply {
            desk.let_the_reply_come();
        } else if let Some(request) = desk.view.next_request() {
            desk.link.ask(&request).unwrap();
        }
        composing(&mut desk, "´e");
        assert_eq!(shown(&desk).as_deref(), Some("´e"), "{reply:?}");

        composed(&mut desk, "é");
        desk.let_the_reply_come();
        assert_typed(&desk, "jébcd\n", "jé".len(), "insert");
    }
}

/// The `escape` came before the composition and leaves the typing mode: there is no place for it then.
#[test]
fn a_composition_is_given_up_when_a_row_takes_the_place_away() {
    for reply in BOTH {
        let mut desk = Desk::on_text("one\n");
        desk.press("i");
        press_keys(&mut desk, "a escape", reply);
        composing(&mut desk, "´");
        desk.let_the_reply_come();

        assert_eq!(shown(&desk), None, "{reply:?}");
        assert_typed(&desk, "aone\n", 0, "normal");
        desk.press("x");
        assert_eq!(desk.text(), "one\n", "keys are taken again");
    }
}

#[test]
fn a_composition_is_given_up_when_the_mode_is_set_by_name() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    composing(&mut desk, "´");
    desk.view
        .run(sorcerer_ide_view::actions::action::Action::Set {
            context: "mode".to_string(),
            value: "normal".to_string(),
        });
    assert_eq!(shown(&desk), None);
}

fn an_unsaved_block() -> WireBlock {
    WireBlock {
        unsaved: true,
        ..block(1, "one\n")
    }
}

/// A document read again brings the block back as lost: there is no cursor, and `escape` works again.
#[test]
fn a_composition_is_given_up_when_the_block_is_lost() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![an_unsaved_block()]);
    press(&mut view, "i");
    view.take(Input::Composing("´".to_string()));
    assert!(view.frame().composition.is_some());

    view.take(pushed(change(1, 0, "x")));
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![lost_block(1)]));

    assert!(view.selections().is_empty());
    assert!(view.frame().composition.is_none());
    press(&mut view, "escape");
    assert_eq!(view.context("mode"), Some("normal"));
}

// --- The connection is gone ------------------------------------------------------------------------

/// The prompt needs no core, so a composition in it goes on.
#[test]
fn a_composition_in_the_prompt_goes_on_with_the_core_gone() {
    let mut desk = Desk::on_text("one\n");
    desk.press(":");
    composing(&mut desk, "´");
    desk.lose_the_connection();
    assert_eq!(shown(&desk).as_deref(), Some("´"));

    composing(&mut desk, "´e");
    assert_eq!(shown(&desk).as_deref(), Some("´e"));
    composed(&mut desk, "é");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("é"));
}

#[test]
fn text_composed_in_the_text_with_the_core_gone_says_so() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.lose_the_connection();
    composed(&mut desk, "é");
    assert!(desk.view.status().contains("not answering"));
    assert_eq!(desk.text(), "one\n");
}

// --- Line ends and a mapping with no modes ---------------------------------------------------------

#[test]
fn line_ends_in_composed_text_are_those_of_the_file() {
    let mut desk = Desk::on_text("a\r\nb\r\n");
    desk.press("i");
    composed(&mut desk, "x\ny");
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "x\r\nya\r\nb\r\n");
}

/// The record keeps the text as it was given, so `.` in a line that ends another way does right there. The
/// same holds for text that an action brings.
#[test]
fn a_line_end_in_typed_text_is_that_of_the_line_it_goes_into() {
    let mut desk = Desk::on_text("a\r\nb\nc\n");
    desk.press("i");
    composed(&mut desk, "x\ny");
    desk.let_the_reply_come();
    desk.press("escape");
    assert_eq!(desk.text(), "x\r\nya\r\nb\nc\n");
    let record = desk.view.recorded_change().unwrap();
    let as_given = Action::InsertText(Some("x\ny".to_string()));
    assert!(record.actions.contains(&as_given), "{record:?}");

    desk.press("j .");
    assert_eq!(desk.text(), "x\r\nya\r\nx\nyb\nc\n");

    let mut desk = Desk::on_text("a\r\nb\n");
    desk.view.run(as_given);
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "x\r\nya\r\nb\n");
}

#[test]
fn line_ends_in_composed_text_are_left_out_of_the_prompt() {
    let mut desk = Desk::on_text("one\n");
    desk.press(":");
    composed(&mut desk, "m\no");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("mo"));
}

#[test]
fn a_mapping_with_no_modes_types_composed_text() {
    let plain = "name = \"plain\"\n[[layer]]\ntyped = \"into_the_text\"\n";
    let mut desk = Desk::with_mapping(plain, "one\n");
    assert!(desk.view.takes_typed_text());
    composing(&mut desk, "´");
    assert_eq!(shown(&desk).as_deref(), Some("´"));
    composed(&mut desk, "é");
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "éone\n");
}

// --- A composition is held while something waits, and judged once nothing does --------------------

/// `ctrl-t` leaves the typing mode, types a `T` and goes back: the place is gone only in the middle.
const A_ROW_THAT_LEAVES_AND_RETURNS: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."ctrl-t" = ["set mode normal", "insert_text T", "set mode insert"]
"#;

/// The row sets the typing mode only after its reply: a composition opened meanwhile is held, the key
/// `e` is dropped, and the `é` is typed in its turn.
#[test]
fn a_composition_opened_while_a_row_into_typing_waits_is_held() {
    for (keys, text) in [
        ("o", "one two\né\n"),
        ("O", "é\none two\n"),
        ("c w", "é two\n"),
        ("x i", "éne two\n"),
    ] {
        let mut desk = Desk::on_text("one two\n");
        desk.press_with_the_reply_held(keys);
        composing(&mut desk, "´");
        assert_eq!(shown(&desk).as_deref(), Some("´"), "{keys}");
        desk.press_with_the_reply_held("e");
        composed(&mut desk, "é");
        desk.let_the_reply_come();

        assert_eq!(desk.text(), text, "{keys}");
        assert_eq!(shown(&desk), None);
    }
}

#[test]
fn a_composition_is_held_over_an_escape_and_an_o_in_line() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a escape o");
    composing(&mut desk, "´");
    assert_eq!(shown(&desk).as_deref(), Some("´"));
    composed(&mut desk, "é");
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "aone\né\n");
}

/// The place is gone in the middle of a row and back at its end: the composition stays open.
#[test]
fn a_row_that_leaves_the_typing_mode_and_returns_keeps_it_open() {
    for keys in ["ctrl-t", "a ctrl-t"] {
        let mut desk = Desk::with_mapping(A_ROW_THAT_LEAVES_AND_RETURNS, "one\n");
        desk.press("i");
        desk.press_with_the_reply_held(keys);
        composing(&mut desk, "´");
        desk.let_the_reply_come();

        assert_eq!(shown(&desk).as_deref(), Some("´"), "{keys}");
        composed(&mut desk, "é");
        desk.let_the_reply_come();
        let typed = if keys == "ctrl-t" {
            "Téone\n"
        } else {
            "aTéone\n"
        };
        assert_eq!(desk.text(), typed, "{keys}");
    }
}

/// With an `escape` in line it is held while the line runs, and given up when it is empty and the place
/// is gone. The next key works.
#[test]
fn a_composition_is_held_until_the_line_is_empty_and_then_judged() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a escape");
    composing(&mut desk, "´");
    assert_eq!(shown(&desk).as_deref(), Some("´"));

    desk.let_the_reply_come();
    assert_eq!(shown(&desk), None);
    assert_typed(&desk, "aone\n", 0, "normal");
    desk.press("x");
    assert_eq!(desk.text(), "one\n");
}

/// A prompt's composition is held while the document of the next connection comes, and stays.
#[test]
fn a_composition_in_the_prompt_stays_over_the_next_connection() {
    let mut desk = Desk::on_text("one\n");
    desk.press(":");
    composing(&mut desk, "´");
    desk.lose_the_connection();
    desk.connect_again();
    assert_eq!(shown(&desk).as_deref(), Some("´"));

    desk.press("e");
    composed(&mut desk, "é");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("é"));
}

/// With `j k` bound, a `j` in line behind a reply is typed when the composition has opened, as it would
/// be if the reply had come at once: a `k` after it is a letter.
#[test]
fn a_key_in_line_is_taken_in_when_a_composition_opens_behind_it() {
    let mut desk = Desk::with_mapping(SEQUENCES, "bcd\n");
    desk.press("i");
    desk.press_with_the_reply_held("a j");
    composing(&mut desk, "´");
    composing(&mut desk, "");
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "ajbcd\n");

    desk.press("k");
    assert_typed(&desk, "ajkbcd\n", "ajk".len(), "insert");
}

/// What is in line when the connection closes is typing in doubt, whatever it is.
#[test]
fn text_composed_and_in_line_when_the_connection_closes_is_in_doubt() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a");
    composed(&mut desk, "é");
    desk.lose_the_connection();
    assert!(
        desk.view
            .status()
            .contains("Look at the last thing you typed")
    );
    assert_eq!(desk.text(), "one\n");
}
