//! Keys: how a press is matched and spelt, and how one moves the cursor. The view shows version A
//! of `fixed_clock.rs`, whose line 1 starts at byte 0, line 2 (empty) at 56 and line 3 at 57.

mod support;

use std::time::Duration;

use sorcerer_ide_view::actions::action::OperatorName;
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::frame::{Cursor, CursorShape};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::keys::key_state::KeyState;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::prompt::Prompt;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::view::View;
use sorcerer_ide_view::waiting::{Waiting, WaitingOperator};
use support::{A_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, press};

const WAIT: Duration = Duration::from_secs(10);

const NONE: Modifiers = Modifiers {
    control: false,
    option: false,
    shift: false,
    command: false,
};
const CONTROL: Modifiers = Modifiers {
    control: true,
    ..NONE
};
const OPTION: Modifiers = Modifiers {
    option: true,
    ..NONE
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};

#[test]
fn a_settled_view_has_a_cursor_on_the_first_line() {
    let view = view_of_version_a(20);

    assert_eq!(view.selections()[0].head(), Position { block: 1, byte: 0 });
    assert!(view.selections()[0].is_empty());
    assert_eq!(
        view.frame().cursor,
        Some(Cursor {
            row: 1,
            column: 0,
            shape: CursorShape::Block
        })
    );
}

#[test]
fn j_moves_the_cursor_down_a_line_and_k_back() {
    let mut view = view_of_version_a(20);

    press(&mut view, "j");
    assert_eq!(view.selections()[0].head().byte, 56);
    assert_eq!(view.frame().cursor.unwrap().row, 2);

    press(&mut view, "k");
    assert_eq!(view.selections()[0].head().byte, 0);
}

#[test]
fn the_cursor_stays_on_the_first_and_the_last_line() {
    let mut view = view_of_version_a(20);

    press(&mut view, "k");
    assert_eq!(view.selections()[0].head().byte, 0);

    press(&mut view, &["j"; 40].join(" "));
    assert_eq!(view.selections()[0].head().byte, 1044);
}

#[test]
fn a_key_that_is_not_bound_moves_nothing() {
    let mut view = view_of_version_a(20);

    press(&mut view, "J ctrl-j escape");

    assert_eq!(view.selections()[0].head().byte, 0);
}

#[test]
fn a_cursor_off_the_rows_shown_is_not_in_the_frame() {
    let mut view = view_of_version_a(20);

    view.take(Input::Wheel { rows: 5 });

    assert_eq!(view.frame().cursor, None);
    assert_eq!(view.selections()[0].head().byte, 0);
}

#[test]
fn a_document_with_no_text_has_no_cursor() {
    let core = TestCore::with_version_a();
    let mut view = settled_view(&core, None, 20);

    press(&mut view, "j");

    assert!(view.selections().is_empty());
    assert_eq!(view.frame().cursor, None);
}

#[test]
fn the_cursor_starts_in_the_file_shown_and_crosses_the_next_header() {
    let core = TestCore::with_version_a();
    settled_view(&core, Some(A_PATH), 20);
    let mut view = settled_view(&core, Some(SYSTEM_CLOCK_PATH), 20);
    let (top, below) = (view.blocks()[0].number, view.blocks()[1].number);
    let lines_of_the_top = SYSTEM_CLOCK.lines().count();

    assert_eq!(
        view.selections()[0].head(),
        Position {
            block: top,
            byte: 0
        }
    );
    press(&mut view, &vec!["j"; lines_of_the_top].join(" "));
    assert_eq!(
        view.selections()[0].head(),
        Position {
            block: below,
            byte: 0
        }
    );
    press(&mut view, "k");
    assert_eq!(view.selections()[0].head().block, top);
}

#[test]
fn a_key_is_matched_by_what_it_types_or_by_its_name() {
    assert_eq!(press_of("g", SHIFT, Some('G')).key(), Key::Typed('G'));
    assert_eq!(
        press_of("f", OPTION, Some('ƒ')).key(),
        Key::of_spelling("alt-f").unwrap()
    );
    assert_eq!(
        press_of("tab", SHIFT, None).key(),
        Key::of_spelling("shift-tab").unwrap()
    );
    assert_eq!(
        press_of("space", NONE, Some(' ')).key(),
        Key::of_spelling("space").unwrap()
    );
    assert_eq!(press_of("d", CONTROL, None).key().to_string(), "ctrl-d");
}

#[test]
fn a_press_that_types_nothing_is_matched_by_its_name() {
    assert_eq!(
        press_of("e", NONE, None).key(),
        Key::Named {
            name: "e".to_string(),
            modifiers: NONE
        }
    );
}

#[test]
fn a_key_gives_its_spelling_back() {
    for spelling in [
        "G",
        "$",
        "-",
        "ctrl--",
        "ctrl-d",
        "ctrl-alt-shift-cmd-f12",
        "shift-tab",
        "space",
    ] {
        assert_eq!(Key::of_spelling(spelling).unwrap().to_string(), spelling);
    }
}

#[test]
fn a_spelling_that_no_press_could_match_is_refused() {
    for spelling in [
        "",
        " ",
        "escpe",
        "ctrl-",
        "ctrl-ctrl-d",
        "hyper-d",
        "shift-g",
    ] {
        assert!(Key::of_spelling(spelling).is_err(), "{spelling:?}");
    }
    assert!(Key::of_spelling("escpe").unwrap_err().contains("escpe"));
}

#[test]
fn a_capital_letter_with_a_modifier_is_refused_and_says_how_to_spell_it() {
    assert!(
        Key::of_spelling("ctrl-D")
            .unwrap_err()
            .contains("ctrl-shift-d")
    );
    assert!(
        Key::of_spelling("alt-F")
            .unwrap_err()
            .contains("alt-shift-f")
    );
    assert!(Key::of_spelling("ctrl-shift-d").is_ok());
}

#[test]
fn what_waits_and_the_prompt_are_always_in_the_contexts() {
    let mut keys = KeyState::at_the_start(default_mapping());
    let value = |keys: &KeyState, name: &str| keys.context().value(name).map(str::to_string);

    keys.wait_for(Waiting::default().with_operator(WaitingOperator {
        name: OperatorName::Copy,
        carried: Vec::new(),
    }));
    assert_eq!(value(&keys, "waiting").as_deref(), Some("copy"));
    keys.wait_for(Waiting::default());
    assert_eq!(value(&keys, "waiting").as_deref(), Some("nothing"));

    keys.set_prompt(Some(Prompt::default()));
    assert_eq!(value(&keys, "prompt").as_deref(), Some("open"));
    keys.set_prompt(None);
    assert_eq!(value(&keys, "prompt").as_deref(), Some("closed"));
}

/// A view settled on version A, with `rows` rows of text.
fn view_of_version_a(rows: usize) -> View {
    settled_view(&TestCore::with_version_a(), Some(A_PATH), rows)
}

/// A view of `core`'s document, settled with `show` added at the top, with `rows` rows of text.
fn settled_view(core: &TestCore, show: Option<&str>, rows: usize) -> View {
    let mut view = View::opening(
        show.map(str::to_string),
        Box::new(NoColours),
        default_mapping(),
    );
    settle(&mut view, &core.watching_main(), WAIT).unwrap();
    view.take(Input::Resize { rows });
    view
}

fn press_of(name: &str, modifiers: Modifiers, typed: Option<char>) -> KeyPress {
    KeyPress {
        name: name.to_string(),
        modifiers,
        typed,
    }
}
