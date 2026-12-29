//! What the window asks before it lets the system's input method have a key: whether text may be composed
//! now, and what a press would do.

mod support;

use sorcerer_ide_view::composition::PressWould;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use support::{Desk, press};

/// `j k` and `alt-n` are bound where a person types.
const SEQUENCES: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
keys."alt-n" = "move left"
"#;

/// The key named `name`, held with Option, which types `typed`.
fn with_option(name: &str, typed: char) -> KeyPress {
    KeyPress {
        name: name.to_string(),
        modifiers: Modifiers {
            option: true,
            ..Modifiers::default()
        },
        typed: Some(typed),
    }
}

/// The key that types `typed` by itself.
fn plain(typed: char) -> KeyPress {
    KeyPress {
        name: typed.to_string(),
        modifiers: Modifiers::default(),
        typed: Some(typed),
    }
}

fn named(name: &str) -> KeyPress {
    KeyPress {
        name: name.to_string(),
        modifiers: Modifiers::default(),
        typed: None,
    }
}

#[test]
fn text_may_be_composed_where_it_is_typed_and_while_something_waits() {
    let mut desk = Desk::on_text("one\n");
    assert!(!desk.view.takes_composed_text(), "in the normal mode");

    desk.press_with_the_reply_held("o");
    assert!(!desk.view.takes_typed_text());
    assert!(desk.view.takes_composed_text(), "while the `o` waits");
    desk.let_the_reply_come();
    assert!(desk.view.takes_composed_text(), "while typing");

    desk.press("escape");
    assert!(!desk.view.takes_composed_text(), "in the normal mode again");
    desk.press(":");
    assert!(desk.view.takes_composed_text(), "in the prompt");
}

#[test]
fn a_press_that_no_binding_names_only_types_where_a_person_types() {
    let mut desk = Desk::with_mapping(SEQUENCES, "one\n");
    let dead = with_option("e", '´');
    assert_eq!(desk.view.press_would(&dead), PressWould::DoMore);

    desk.press("i");
    assert_eq!(desk.view.press_would(&dead), PressWould::OnlyType);
    assert_eq!(desk.view.press_would(&plain('\'')), PressWould::OnlyType);
    for does_more in [plain('j'), with_option("n", '˜'), named("escape")] {
        let would = desk.view.press_would(&does_more);
        assert_eq!(would, PressWould::DoMore, "{does_more:?}");
    }
}

/// `j` waits for a `k`. A dead key after it ends that, and by itself it only types.
#[test]
fn a_press_that_ends_a_sequence_is_judged_by_itself() {
    let mut desk = Desk::with_mapping(SEQUENCES, "one\n");
    desk.press("i j");

    assert_eq!(
        desk.view.press_would(&with_option("e", '´')),
        PressWould::OnlyType
    );
    assert_eq!(desk.view.press_would(&plain('k')), PressWould::DoMore);
    assert_eq!(desk.view.pending_keys(), "j", "nothing was pressed");
}

#[test]
fn what_a_press_would_do_is_not_known_while_something_waits() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    press(&mut desk.view, "a");

    assert_eq!(desk.view.press_would(&plain('b')), PressWould::WaitItsTurn);
}

#[test]
fn the_view_tells_of_the_composition_that_is_open() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    assert_eq!(desk.view.composition(), None);

    desk.view.take(Input::Composing("´".to_string()));

    let open = desk.view.composition().map(|open| open.text.as_str());
    assert_eq!(open, Some("´"));
}
