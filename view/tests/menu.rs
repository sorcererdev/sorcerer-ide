//! The menu: the list of keys, shown because a sequence that has begun has waited for its next key. No test
//! waits: [`pause`] stands in for the window, which times the wait.

mod support;

use sorcerer_ide_view::frame::KeyHint;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::{Desk, press, view_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `j k` is bound where a person types, and in the prompt.
const J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
[[layer]]
when = "prompt == open"
keys."j k" = "prompt_cancel"
"#;

/// Typing is always on, and there is no mode.
const NO_MODES: &str = r#"
name = "no modes"
[[layer]]
typed = "into_the_text"
keys."ctrl-k ctrl-s" = "save"
"#;

const THREE_KEYS: &str = r#"
name = "three keys"
[[layer]]
keys."ctrl-k a b" = "move left"
keys."ctrl-k c" = "move right"
"#;

#[test]
fn after_a_pause_the_menu_has_the_keys_that_go_on() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "space");
    assert_eq!(listed(&view), None);

    pause(&mut view);

    let after_space = [
        "space ?",
        "space a",
        "space f",
        "space e",
        "space h",
        "space n",
        "space x",
        "space X",
        "space z",
        "space d",
        "space t",
        "space q",
        "space r",
        "space k",
        "space b",
        "space p",
        "space v",
        "space c",
        "space w",
        "space s s",
        "space s p",
        "space > >",
        "space < <",
    ];
    assert_eq!(listed(&view), spelled(&after_space));
    assert_eq!(menu_after(BUILT_IN, "g"), spelled(&["g g"]));
}

#[test]
fn a_key_that_ends_the_sequence_closes_the_menu() {
    let mut desk = Desk::on_version_a();
    desk.press("space");
    pause(&mut desk.view);
    assert!(listed(&desk.view).is_some());
    desk.press("escape");
    assert_eq!(listed(&desk.view), None);

    desk.press("space");
    pause(&mut desk.view);
    desk.press("a");
    assert_eq!(listed(&desk.view), None);
    assert!(desk.view.frame().choices.is_some());
}

#[test]
fn with_no_pause_there_is_no_menu() {
    let mut desk = Desk::on_version_a();

    desk.press("space w");

    assert_eq!(listed(&desk.view), None);
    assert_eq!(desk.view.wait_wanted(), None);
}

/// `d` is a whole binding, whose operator waits for a motion. `d i` is the start of a sequence.
#[test]
fn an_operator_alone_has_no_menu() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "d");
    assert_eq!(view.wait_wanted(), None);

    press(&mut view, "i");
    pause(&mut view);

    let objects = listed(&view).unwrap();
    assert!(objects.contains(&"i w".to_string()), "{objects:?}");
    assert!(!objects.contains(&"w".to_string()), "{objects:?}");
}

#[test]
fn an_open_menu_narrows_at_once() {
    let mut view = view_of(THREE_KEYS);
    press(&mut view, "ctrl-k");
    pause(&mut view);
    assert_eq!(listed(&view), spelled(&["ctrl-k a b", "ctrl-k c"]));

    press(&mut view, "a");

    assert_eq!(listed(&view), spelled(&["ctrl-k a b"]));
    assert_eq!(view.wait_wanted(), None);
}

#[test]
fn pending_keys_that_are_text_do_not_wait() {
    for keys in ["i j", ": j"] {
        let mut view = view_of(J_K);
        press(&mut view, keys);
        assert_eq!(view.pending_keys(), "j", "{keys}");
        assert_eq!(view.wait_wanted(), None, "{keys}");
    }
}

#[test]
fn a_key_that_types_nothing_waits_while_typing() {
    assert_eq!(menu_after(NO_MODES, "ctrl-k"), spelled(&["ctrl-k ctrl-s"]));
}

#[test]
fn a_wait_for_earlier_keys_is_dropped() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "g");
    let earlier = view.wait_wanted().unwrap();
    press(&mut view, "escape g");

    view.take(Input::KeysHaveWaited(earlier));
    assert_eq!(listed(&view), None);

    pause(&mut view);
    assert_eq!(listed(&view), spelled(&["g g"]));
}

#[test]
fn the_menu_gives_way_to_the_full_list() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "space");
    pause(&mut view);

    press(&mut view, "?");
    assert!(listed(&view).unwrap().contains(&"w".to_string()));

    press(&mut view, "space ?");
    assert_eq!(listed(&view), None);
}

/// A binding with a name in the mapping has that, and any other the text of its actions.
#[test]
fn the_menu_has_the_names() {
    let labels_after = |keys: &str| -> Vec<String> {
        let mut view = view_of(BUILT_IN);
        press(&mut view, keys);
        pause(&mut view);
        let lines = view.frame().keys.unwrap();
        lines.iter().map(|line| line.label().to_string()).collect()
    };

    let after_space = [
        "show all keys",
        "find a definition",
        "open a file",
        "the files and their definitions",
        "history of this definition",
        "make a new file",
        "remove this block",
        "remove all blocks",
        "the whole file, and back",
        "delete this definition",
        "give an agent a task",
        "ask an agent a question",
        "review what agents changed",
        "keep this change",
        "take this change back",
        "your notes, and back",
        "code and notes side by side, or one",
        "choose a color theme",
        "save",
        "search: lines",
        "search: all files",
        "shift right",
        "shift left",
    ];
    assert_eq!(labels_after("space"), after_space);
    assert_eq!(labels_after("g"), ["move first_line"]);
}

/// The menu takes 23 rows at most, and leaves the text 3 as the full list does.
#[test]
fn a_long_menu_has_23_rows() {
    for (height, rows_of_keys) in [(40, 23), (26, 23), (25, 22), (20, 17)] {
        let mut view = view_of(&with_24_keys());
        view.take(Input::Resize { rows: height });
        press(&mut view, "ctrl-k");
        assert_eq!(view.frame().key_rows, 0);

        pause(&mut view);

        let frame = view.frame();
        assert_eq!(frame.keys.unwrap().len(), 24);
        assert_eq!(frame.key_rows, rows_of_keys, "{height}");
        assert_eq!(frame.rows.len(), height - rows_of_keys, "{height}");
    }
}

/// All 23 keys that go on from `space` are in a window of 26 rows. The menu has room for no more.
#[test]
fn the_menu_after_space_leaves_no_key_out() {
    let mut view = view_of(BUILT_IN);
    view.take(Input::Resize { rows: 26 });
    press(&mut view, "space");
    pause(&mut view);

    let frame = view.frame();
    assert_eq!((frame.key_rows, frame.keys.unwrap().len()), (23, 23));
}

/// The text keeps 3 rows, and the line with the cursor is one of them. A window of 3 rows has no room for a menu.
#[test]
fn in_a_small_window_the_line_with_the_cursor_is_seen_above_the_menu() {
    for (height, rows_of_keys) in [(10, 7), (5, 2), (3, 0)] {
        let mut view = view_of(BUILT_IN);
        view.take(Input::Resize { rows: height });
        press(&mut view, "G space");

        pause(&mut view);

        let frame = view.frame();
        assert_eq!(frame.key_rows, rows_of_keys, "{height}");
        assert_eq!(frame.rows.len(), 3, "{height}");
        assert!(frame.cursor.is_some(), "{height}");
    }
}

fn with_24_keys() -> String {
    let bindings: String = ('a'..='x')
        .map(|letter| format!("keys.\"ctrl-k {letter}\" = \"move left\"\n"))
        .collect();
    format!("name = \"24 keys\"\n[[layer]]\n{bindings}")
}

/// Tells the view that the keys have waited, if it wants to know, as the window does after a short time.
fn pause(view: &mut View) {
    if let Some(wait) = view.wait_wanted() {
        view.take(Input::KeysHaveWaited(wait));
    }
}

/// The keys listed once `keys` were pressed and a pause followed, or `None` where no list is shown.
fn menu_after(mapping: &str, keys: &str) -> Option<Vec<String>> {
    let mut view = view_of(mapping);
    press(&mut view, keys);
    pause(&mut view);
    listed(&view)
}

fn listed(view: &View) -> Option<Vec<String>> {
    let spelling = |line: KeyHint| line.keys;
    let lines = view.frame().keys?;
    Some(lines.into_iter().map(spelling).collect())
}

fn spelled(keys: &[&str]) -> Option<Vec<String>> {
    Some(keys.iter().map(|each| each.to_string()).collect())
}

fn view_of(mapping: &str) -> View {
    view_with_mapping(mapping, 20)
}
