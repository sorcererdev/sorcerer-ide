//! `cmd-c`, `cmd-x` and `cmd-v`: the keys that copy and paste in every other program. The text they put in is
//! typed text like any other.

mod support;

use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::Input;
use support::asked::edits_sent;
use support::keys::assert_typed;
use support::{Clipboard, Desk, press, run};

/// `j k` is bound where a person types, as the maintainer has it.
const J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

/// The longest text that is sent to the core, 2 MiB.
const LONGEST: usize = 2 * 1024 * 1024;

// --- What a test does ------------------------------------------------------------------------------

/// A desk on `text` with the cursor at `byte` and `held` on the clipboard, after `keys`.
fn after_holding(text: &str, byte: usize, held: &str, keys: &str) -> Desk {
    let mut desk = Desk::with_mapping(J_K, text).at(byte);
    desk.clipboard = Clipboard::holding(held);
    desk.press(keys);
    desk
}

/// The same with nothing on the clipboard.
fn after(text: &str, byte: usize, keys: &str) -> Desk {
    let mut desk = Desk::with_mapping(J_K, text).at(byte);
    desk.press(keys);
    desk
}

fn on_the_clipboard(desk: &Desk) -> Option<&str> {
    desk.clipboard.text.as_deref()
}

// --- cmd-v -----------------------------------------------------------------------------------------

#[test]
fn a_paste_goes_in_at_the_cursor_which_is_then_behind_it() {
    for (keys, text, at, mode) in [
        ("cmd-v", "XYone two\nthree\n", 2, "normal"),
        ("i cmd-v", "XYone two\nthree\n", 2, "insert"),
        ("i a cmd-v b", "aXYbone two\nthree\n", 4, "insert"),
        ("v e cmd-v", "XY two\nthree\n", 2, "normal"),
        ("w v 0 cmd-v", "XYwo\nthree\n", 2, "normal"),
    ] {
        let desk = after_holding("one two\nthree\n", 0, "XY", keys);

        assert_typed(&desk, text, at, mode);
        assert_eq!(edits_sent(&desk).last().unwrap().len(), 1, "{keys}");
    }
}

#[test]
fn a_paste_over_a_selection_copies_nothing() {
    for keys in ["v e cmd-v", "V cmd-v"] {
        let mut desk = after_holding("one two\nthree\n", 0, "X\n", keys);

        assert_eq!(on_the_clipboard(&desk), Some("X\n"), "{keys}");
        assert_eq!(desk.view.context("mode"), Some("normal"), "{keys}");
        desk.press("u");
        assert_eq!(desk.text(), "one two\nthree\n", "{keys}");
    }
}

#[test]
fn a_paste_over_whole_lines_takes_their_place() {
    let desk = after_holding("one\ntwo\nthree\n", 4, "X\nY\n", "V cmd-v");

    assert_typed(&desk, "one\nX\nY\nthree\n", 8, "normal");
}

/// They stay whole lines: the text ends as they did, with the line end it brings or with one that is added.
#[test]
fn a_text_over_whole_lines_ends_as_they_did() {
    for (text, byte, held, keys, pasted) in [
        ("abc\ndef\n", 0, "x", "V cmd-v", "x\ndef\n"),
        ("abc\r\ndef\r\n", 0, "x", "V cmd-v", "x\r\ndef\r\n"),
        ("abc\ndef\n", 0, "x\ny", "V j cmd-v", "x\ny\n"),
        ("one\ntwo\n", 4, "X\n", "V cmd-v", "one\nX\n"),
        ("one\ntwo\n", 4, "X", "V cmd-v", "one\nX\n"),
        ("one\ntwo", 4, "X\n", "V cmd-v", "one\nX"),
        ("one\ntwo", 4, "X", "V cmd-v", "one\nX"),
    ] {
        let mut desk = after_holding(text, byte, held, keys);
        assert_eq!(desk.text(), pasted, "{text:?} {held:?}");

        desk.press("u");
        assert_eq!(desk.text(), text, "{text:?} {held:?}");
    }
}

#[test]
fn the_cursor_is_before_a_line_end_that_is_added() {
    let mapping = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == visual_line"
keys."Z" = ["insert_clipboard", "set mode insert"]
"#;
    for (held, text, at) in [("xy", "xy\ndef\n", 2), ("xy\n", "xy\ndef\n", 3)] {
        let mut desk = Desk::with_mapping(mapping, "abc\ndef\n");
        desk.clipboard = Clipboard::holding(held);

        desk.press("V Z");

        assert_typed(&desk, text, at, "insert");
    }
}

/// `enter` at the end of a text gives a line to type on, and a line that is pasted there is all there is.
#[test]
fn a_line_pasted_at_the_end_has_no_empty_one_below_it() {
    for (text, byte, keys, pasted) in [
        ("", 0, "cmd-v", "a\n"),
        ("", 0, "i cmd-v", "a\n"),
        ("one\ntwo", 4, "A cmd-v", "one\ntwoa\n"),
        ("one\ntwo", 4, "A enter", "one\ntwo\n\n"),
        ("one\ntwo\n", 4, "A enter", "one\ntwo\n\n"),
    ] {
        let desk = after_holding(text, byte, "a\n", keys);
        assert_eq!(desk.text(), pasted, "{text:?} {keys}");
    }
}

#[test]
fn a_function_pasted_over_a_block_is_all_there_is_in_it() {
    let mut desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    desk.clipboard = Clipboard::holding("fn then() {\n    1\n}\n");

    desk.press("V G cmd-v");

    assert_eq!(desk.text(), "    fn then() {\n        1\n    }\n");
}

/// What `y y` copied is a line to `p`, and to `cmd-v` it is text like any other.
#[test]
fn a_copied_line_goes_in_where_the_cursor_is() {
    let desk = after("one\ntwo\n", 0, "y y j l cmd-v");

    assert_eq!(desk.text(), "one\ntone\nwo\n");
}

#[test]
fn a_paste_while_typing_is_one_undo_with_the_typing_around_it() {
    let mut desk = after_holding("one\n", 0, "X\nY", "i a cmd-v b escape");
    assert_eq!(desk.text(), "aX\nYbone\n");

    desk.press("u");
    assert_eq!(desk.text(), "one\n");
    desk.press("ctrl-r");
    assert_eq!(desk.text(), "aX\nYbone\n");
}

#[test]
fn a_repeated_paste_types_its_text_again_and_reads_no_clipboard() {
    let mut desk = after_holding("one\ntwo\n", 0, "X", "i cmd-v escape");
    let record = &desk.view.recorded_change().unwrap().actions;
    let typed = Action::InsertText(Some("X".to_string()));
    assert!(record.contains(&typed), "{record:?}");
    assert!(!record.contains(&Action::InsertClipboard), "{record:?}");
    desk.clipboard.text = Some("later".to_string());

    desk.press("j 0 .");

    assert_eq!(desk.text(), "Xone\nXtwo\n");
    assert_eq!(desk.clipboard.times_read, 1);
}

#[test]
fn a_begun_j_stays_before_the_paste() {
    let mut desk = after_holding("one\n", 0, "X", "i j");
    assert_eq!(desk.text(), "one\n");

    desk.press("cmd-v");
    assert_typed(&desk, "jXone\n", 2, "insert");
    desk.press("j k");
    assert_typed(&desk, "jXone\n", 1, "normal");
}

/// With keys pressed while the window reads the clipboard, the text goes in where it was asked for.
#[test]
fn keys_after_a_paste_wait_for_it() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.clipboard = Clipboard::holding("X");

    press(&mut desk.view, "i j cmd-v a j k");
    desk.let_the_reply_come();

    assert_typed(&desk, "jXaone\n", 2, "normal");
}

#[test]
fn the_text_gets_the_line_ends_of_the_file() {
    for (text, held, pasted) in [
        ("one\n", "X\r\nY\r\n", "X\nY\none\n"),
        ("one\n", "X\rY", "X\nYone\n"),
        ("one\r\ntwo\r\n", "X\nY\n", "X\r\nY\r\none\r\ntwo\r\n"),
    ] {
        for keys in ["cmd-v", "i cmd-v"] {
            let desk = after_holding(text, 0, held, keys);
            assert_eq!(desk.text(), pasted, "{held:?} {keys}");
        }
    }
}

/// The function has four blanks before each line, which are not drawn.
#[test]
fn the_text_gets_the_indentation_that_is_hidden() {
    let text = "    fn a() {\n        1\n    }\n";
    for keys in ["cmd-v", "i cmd-v"] {
        let desk = after_holding(text, 4, "if b {\n    2\n}\n", keys);

        assert_eq!(
            desk.text(),
            "    if b {\n        2\n    }\n    fn a() {\n        1\n    }\n",
            "{keys}"
        );
    }
}

#[test]
fn a_clipboard_with_no_text_ends_the_row() {
    let mapping = r#"
name = "test"
parent = "vim"
[[layer]]
keys."Z" = ["insert_clipboard", "move down"]
"#;
    for (held, text, line_start) in [(None, "one\ntwo\n", 0), (Some("X"), "Xone\ntwo\n", 6)] {
        let mut desk = Desk::with_mapping(mapping, "one\ntwo\n");
        desk.clipboard.text = held.map(str::to_string);

        desk.press("Z");

        assert_typed(&desk, text, line_start, "normal");
        let says_so = desk.view.status() == "the clipboard holds no text";
        assert_eq!(says_so, held.is_none());
    }
}

/// A person goes on typing after it, and what was selected is still there.
#[test]
fn a_clipboard_with_no_text_changes_nothing() {
    let mut desk = after("one\n", 0, "i a cmd-v b");
    assert_typed(&desk, "abone\n", 2, "insert");

    desk.press("escape 0 v cmd-v");
    assert_eq!(desk.text(), "abone\n");
    assert_eq!(desk.view.status(), "the clipboard holds no text");
}

#[test]
fn a_text_that_is_too_long_is_not_sent() {
    for keys in ["cmd-v", "i cmd-v", "v cmd-v"] {
        let desk = after_holding("one\n", 0, &"x".repeat(LONGEST + 1), keys);

        assert_eq!(desk.text(), "one\n", "{keys}");
        assert_eq!(desk.view.status(), "the text to paste is too long");
        assert!(edits_sent(&desk).is_empty(), "{keys}");
    }
}

/// The input method has the keyboard then: the key is not the view's.
#[test]
fn a_paste_with_a_composition_open_is_not_made() {
    let mut desk = after_holding("one\n", 0, "X", "i");
    desk.view.take(Input::Composing("´".to_string()));

    desk.press("cmd-v");
    assert_eq!(desk.clipboard.times_read, 0);
    let shown = desk.view.frame().composition.map(|shown| shown.text);
    assert_eq!(shown.as_deref(), Some("´"));

    desk.view.take(Input::Composed("é".to_string()));
    desk.let_the_reply_come();
    assert_typed(&desk, "éone\n", "é".len(), "insert");
}

#[test]
fn the_prompt_gets_the_first_line() {
    for (held, line) in [
        ("move down", "move down"),
        ("move down\r\nmove up\r\n", "move down"),
        ("\nmove up", ""),
    ] {
        let desk = after_holding("one\ntwo\n", 0, held, ": cmd-v");

        assert_eq!(desk.view.frame().prompt.as_deref(), Some(line), "{held:?}");
        assert_eq!(desk.text(), "one\ntwo\n");
    }
}

#[test]
fn a_selection_is_left_alone_by_a_paste_into_the_prompt() {
    let desk = after_holding("one\ntwo\n", 0, "q", "v e : cmd-v");

    assert_eq!(desk.view.frame().prompt.as_deref(), Some("q"));
    assert_eq!(desk.text(), "one\ntwo\n");
}

#[test]
fn a_paste_can_be_run_by_its_name() {
    let mut desk = after_holding("one\n", 0, "X", "l");

    run(&mut desk.view, "insert_clipboard");
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "oXne\n");
}

// --- cmd-c -----------------------------------------------------------------------------------------

#[test]
fn a_copy_with_nothing_selected_takes_the_line() {
    for (text, byte, keys, copied, mode) in [
        ("one\ntwo\n", 5, "cmd-c", "two\n", "normal"),
        ("one\ntwo\n", 5, "i cmd-c", "two\n", "insert"),
        ("one\ntwo", 5, "cmd-c", "two\n", "normal"),
        ("one\ntwo", 5, "i cmd-c", "two\n", "insert"),
    ] {
        let desk = after(text, byte, keys);

        assert_eq!(on_the_clipboard(&desk), Some(copied), "{keys}");
        assert_typed(&desk, text, byte, mode);
        assert!(edits_sent(&desk).is_empty(), "{keys}");
    }
}

#[test]
fn a_copy_of_a_selection_leaves_it_selected() {
    for (keys, copied, mode) in [
        ("v e cmd-c", "one", "visual"),
        ("V cmd-c", "one two\n", "visual_line"),
    ] {
        let mut desk = after("one two\nthree\n", 0, keys);
        assert_eq!(on_the_clipboard(&desk), Some(copied), "{keys}");
        assert_eq!(desk.view.context("mode"), Some(mode), "{keys}");

        desk.press("cmd-x");
        assert_eq!(on_the_clipboard(&desk), Some(copied), "{keys}");
        assert_eq!(desk.text(), "one two\nthree\n".replacen(copied, "", 1));
    }
}

#[test]
fn a_copy_while_typing_does_not_end_the_change() {
    let mut desk = after("one\n", 0, "i a cmd-c b escape");
    assert_eq!(on_the_clipboard(&desk), Some("aone\n"));
    assert_eq!(desk.text(), "abone\n");

    desk.press("u");
    assert_eq!(desk.text(), "one\n");
}

/// What another program has copied since would be lost otherwise.
#[test]
fn a_copy_while_typing_is_not_repeated() {
    let mut desk = after("one\ntwo\n", 0, "i a cmd-c b escape j 0");
    desk.clipboard = Clipboard::holding("later");

    desk.press(".");

    assert_eq!(desk.text(), "abone\nabtwo\n");
    assert_eq!(on_the_clipboard(&desk), Some("later"));
}

#[test]
fn a_cut_while_typing_is_repeated() {
    let mut desk = after("one\ntwo\nthree\nfour\n", 0, "i cmd-x a escape");
    assert_eq!(desk.text(), "atwo\nthree\nfour\n");

    desk.press("j 0 .");

    assert_eq!(desk.text(), "atwo\nafour\n");
    assert_eq!(on_the_clipboard(&desk), Some("three\n"));
}

/// The cursor is on the last line, which is empty and has no line end: `v d` and `v y` find nothing there.
#[test]
fn a_selection_of_nothing_is_left_with_nothing_copied() {
    for keys in ["v cmd-c", "v cmd-x", "v y", "v d"] {
        for (text, byte) in [("one\n\n", 4), ("", 0)] {
            let desk = after_holding(text, byte, "held", keys);

            assert_typed(&desk, text, byte, "normal");
            assert_eq!(on_the_clipboard(&desk), Some("held"), "{text:?} {keys}");
        }
    }
}

/// The blanks that `enter` gave a line go when a person leaves it with nothing typed. A copy does not leave it.
#[test]
fn a_copy_leaves_the_indentation_that_was_given() {
    let mut desk = after("one\n  two\n", 6, "A enter cmd-c");
    assert_eq!(desk.text(), "one\n  two\n  \n");
    assert_eq!(on_the_clipboard(&desk), Some("  \n"));

    desk.press("x");
    assert_eq!(desk.text(), "one\n  two\n  x\n");
}

// --- cmd-x -----------------------------------------------------------------------------------------

#[test]
fn a_cut_copies_and_takes_out() {
    for (keys, copied, text, mode) in [
        ("cmd-x", "one two\n", "three\n", "normal"),
        ("i cmd-x", "one two\n", "three\n", "insert"),
        ("v e cmd-x", "one", " two\nthree\n", "normal"),
        ("V cmd-x", "one two\n", "three\n", "normal"),
    ] {
        let mut desk = after("one two\nthree\n", 0, keys);
        assert_eq!(on_the_clipboard(&desk), Some(copied), "{keys}");
        assert_typed(&desk, text, 0, mode);

        desk.press("escape u");
        assert_eq!(desk.text(), "one two\nthree\n", "{keys}");
    }
}

#[test]
fn a_cut_while_typing_is_one_undo_with_the_typing() {
    let mut desk = after("one\ntwo\n", 0, "i a cmd-x b cmd-v escape");
    assert_eq!(desk.text(), "tbaone\nwo\n");

    desk.press("u");
    assert_eq!(desk.text(), "one\ntwo\n");
}

// --- What waits ------------------------------------------------------------------------------------

/// An operator that waits for a motion is given up, as by any key that is none.
#[test]
fn nothing_is_left_waiting() {
    for keys in ["d cmd-v", "3 cmd-v", "d cmd-c", "3 cmd-c", "\" cmd-c"] {
        let mut desk = Desk::with_mapping(J_K, "one\ntwo\nthree\nfour\n");
        press(&mut desk.view, keys);
        desk.let_the_reply_come();

        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{keys}");
        assert_eq!(desk.view.context("count"), Some("none"), "{keys}");
        assert_eq!(desk.text(), "one\ntwo\nthree\nfour\n", "{keys}");
        assert_eq!(desk.view.next_effect(), None::<Effect>, "{keys}");
    }
}
