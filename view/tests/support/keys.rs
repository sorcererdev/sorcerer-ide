//! Pressing keys in a test, written as a mapping spells them.

use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::view::View;

/// Presses each of `keys` in turn. They are in the mapping's spelling with a space between two:
/// `"3 6 G"` presses three keys, and `"ctrl-d"` one.
pub fn press(view: &mut View, keys: &str) {
    for spelling in keys.split(' ') {
        view.take(Input::Key(press_spelt(spelling)));
    }
}

/// The press a keyboard makes for `spelling`. `G` is a press that types `G`, `space` one that
/// types a space, and `ctrl-d` and `escape` type nothing.
fn press_spelt(spelling: &str) -> KeyPress {
    match Key::of_spelling(spelling).unwrap() {
        Key::Typed(typed) => KeyPress {
            name: typed.to_lowercase().to_string(),
            modifiers: Modifiers {
                shift: typed.is_uppercase(),
                ..Modifiers::default()
            },
            typed: Some(typed),
        },
        Key::Named { name, modifiers } => {
            let types_a_space = name == "space" && !modifiers.control && !modifiers.command;
            KeyPress {
                name,
                modifiers,
                typed: types_a_space.then_some(' '),
            }
        }
    }
}
