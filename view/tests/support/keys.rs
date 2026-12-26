//! Pressing keys in a test, written as a mapping spells them.

use std::time::Duration;

use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;

use super::core::{A_PATH, TestCore};

/// How long any one reply is awaited: far longer than an answer in memory takes, so it never
/// decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

/// Presses each of `keys` in turn. They are in the mapping's spelling with a space between two:
/// `"3 6 G"` presses three keys, and `"ctrl-d"` one.
pub fn press(view: &mut View, keys: &str) {
    for spelling in keys.split(' ') {
        view.take(Input::Key(press_spelt(spelling)));
    }
}

/// A view settled on version A with `rows` rows of text, its mapping read from `toml`. The
/// mapping may name a built-in one as its parent.
pub fn view_with_mapping(toml: &str, rows: usize) -> View {
    let mapping = read_mapping(toml, &|name| built_in(name)).unwrap();
    let mut view = View::opening(Some(A_PATH.to_string()), Box::new(NoColours), mapping);
    let core = TestCore::with_version_a();
    settle(&mut view, &core.watching_main(), WAIT).unwrap();
    view.take(Input::Resize { rows });
    view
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
