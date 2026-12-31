//! New lines and their indent: `a`, `I`, `A`, `o`, `O` and `enter`, and when an indent that nobody typed
//! after goes out again.

mod support;

use sorcerer_ide::protocol::messages::Request;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edit_asked, edits_in, edits_sent};
use support::by_hand::{block_after, change, pushed, refused, replacing, text_of_main, typed};
use support::keys::{agent_renames_at, assert_typed};
use support::{
    Desk, SYSTEM_CLOCK_PATH, VERSION_A, anchor_and_head, block, document, head, press, run,
    view_of_blocks_with_mapping,
};

/// The first line of a node of the system clock.
const START_OF_2026: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// The built-in mapping, with two keys that leave typing, an undo and a new line while typing, and rows
/// of a new line and one action more: `z` types on it, and that of `Z` cannot run.
const NEW_LINES: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
keys."ctrl-z" = "undo"
keys."ctrl-o" = "open_line below"
[[layer]]
when = "mode == normal and prompt == closed"
keys."z" = ["open_line below", "insert_text x"]
keys."Z" = ["open_line below", "prompt_accept", "insert_text x"]
"#;

/// The desk after `keys` are pressed at the byte `at` of `text`.
fn desk_after(text: &str, at: usize, keys: &str) -> Desk {
    let mut desk = Desk::with_mapping(NEW_LINES, text).at(at);
    desk.press(keys);
    desk
}

/// A view of `  a` and `b` in which `o` has made a line between them, in group 1. Nobody has typed after
/// its indent, which is the bytes 4 to 6.
fn view_with_an_indent_given() -> View {
    let mut view = view_of_blocks_with_mapping(NEW_LINES, vec![block(1, "  a\nb\n")]);
    press(&mut view, "o");
    assert_eq!(
        edit_and_group_asked(&mut view),
        ((3, 3), "\n  ".to_string(), None)
    );
    view.take(typed(vec![change(1, 3, "\n  ")]));
    assert_eq!((view.blocks()[0].text.as_str(), head(&view)), (GIVEN, 6));
    view
}

/// The text of that view, and the edit that takes the indent out in the group of its change.
const GIVEN: &str = "  a\n  \nb\n";
const TAKEN_OUT: ((usize, usize), String, Option<u64>) = ((4, 6), String::new(), Some(1));

#[test]
fn the_run_at_the_end() {
    let mut desk = Desk::on_version_a();

    desk.press("3 6 G A ( ) escape");
    assert_eq!(desk.view.blocks()[0].version[..8], *"f7dc094e");

    desk.press("u");
    assert_eq!(desk.view.blocks()[0].version[..8], *"5613ed51");
}

#[test]
fn a_new_line_has_the_indent_and_line_end_of_its_own() {
    for keys in ["A enter x escape", "o x escape"] {
        let desk = desk_after("\ta\r\nb", 0, keys);
        assert_eq!(desk.text(), "\ta\r\n\tx\r\nb", "{keys}");
    }
    for (keys, text) in [
        ("O x escape", "a\r\nx\r\nb"),
        // The last line has no line end of its own, and has that of the line above it.
        ("o x escape", "a\r\nb\r\nx\r\n"),
        ("i enter escape", "a\r\n\r\nb"),
    ] {
        assert_eq!(desk_after("a\r\nb", 3, keys).text(), text, "{keys}");
    }
}

#[test]
fn an_indent_nobody_typed_after_goes() {
    for (text, keys, left, at) in [
        ("  a", "A enter enter x escape", "  a\n\n  x\n", 7),
        ("  a", "o escape", "  a\n\n", 4),
        ("  a\nb", "O escape", "\n  a\nb", 0),
        ("  a\nb", "c c escape", "\nb", 0),
        ("  a\nb", "V c escape", "\nb", 0),
        ("  a\nb", "c c enter x escape", "\n  x\nb", 3),
        // It is on the only line, and on the last one.
        ("  a", "c c escape", "", 0),
        ("b\n  a", "j c c escape", "b\n\n", 2),
        // Two keys leave the typing, the first of them a move.
        ("  a\nb", "o j k", "  a\n\nb", 4),
        ("a\nb", "o j k", "a\n\nb", 2),
        ("  a\nb", "A enter enter j k", "  a\n\n\nb", 5),
    ] {
        // The cursor is at the first place there is: behind the blanks where they are all hidden.
        let mut desk = Desk::with_mapping(NEW_LINES, text);
        desk.press(keys);
        assert_typed(&desk, left, at, "normal");
    }
}

/// `backspace` takes the blanks of the indent from its last stop on, here one of three and then two. What is left
/// is still what the editor gave.
#[test]
fn what_backspace_leaves_of_an_indent_is_still_given() {
    for (keys, left, at) in [
        ("o backspace escape", "   a\n\nb", 5),
        ("o backspace backspace escape", "   a\n\nb", 5),
        ("o backspace j k", "   a\n\nb", 5),
        ("A enter backspace escape", "   a\n\nb", 5),
        ("c c backspace escape", "\nb", 0),
        // The next line gets what is left.
        ("o backspace enter x escape", "   a\n\n  x\nb", 8),
        // The whole indent goes, and then the line.
        ("o backspace backspace backspace escape", "   a\nb", 3),
        ("A enter backspace backspace backspace escape", "   a\nb", 3),
        // Somebody has typed after it.
        ("o backspace x escape", "   a\n  x\nb", 7),
        ("o backspace x backspace escape", "   a\n  \nb", 6),
    ] {
        let mut desk = desk_after("   a\nb", 0, keys);
        assert_typed(&desk, left, at, "normal");

        desk.press("u");
        assert_eq!(desk.text(), "   a\nb", "{keys}");
    }
}

#[test]
fn and_one_somebody_typed_after_stays() {
    for (keys, left) in [
        ("o x backspace escape", "  a\n  \nb"),
        ("o x backspace backspace escape", "  a\n\nb"),
        ("o space escape", "  a\n   \nb"),
        ("o x backspace enter x escape", "  a\n  \n  x\nb"),
        // The line that is broken off keeps it, as it holds more.
        ("i enter escape", "  \n  a\nb"),
        // This one was there before.
        ("C escape", "  \nb"),
    ] {
        let desk = desk_after("  a\nb", 2, keys);
        assert_eq!(desk.text(), left, "{keys}");
    }
}

#[test]
fn the_indent_goes_with_its_change() {
    for keys in ["o escape", "A enter enter escape", "c c escape", "o j k"] {
        let mut desk = desk_after("  a\nb\n", 2, keys);
        let made = desk.text();

        desk.press("u");
        assert_eq!(desk.text(), "  a\nb\n", "{keys}");
        desk.press("ctrl-r");
        assert_eq!(desk.text(), made, "{keys}");
        desk.press("u u");
        assert_eq!(desk.view.status(), "nothing to undo.", "{keys}");
    }
}

/// Neither `o` nor `enter` leaves the cursor on a line that is not there.
#[test]
fn a_line_below_the_last() {
    for text in ["a", "a\n"] {
        for keys in ["o escape", "A enter escape"] {
            let desk = desk_after(text, 0, keys);
            assert_typed(&desk, "a\n\n", 2, "normal");
        }
    }
    for (keys, at) in [("o escape", 1), ("O escape", 0), ("i enter escape", 1)] {
        let desk = desk_after("", 0, keys);
        assert_typed(&desk, "\n\n", at, "normal");
    }
}

#[test]
fn an_agent_edits_above_a_given_indent() {
    let mut desk = Desk::on_version_a().at(1036);
    desk.press("o");

    agent_renames_at(&desk);
    desk.take_pushes_up_to(2);
    desk.press("escape");

    let renamed = VERSION_A.replace("pub fn at(", "pub fn at_time(");
    let mut lines: Vec<&str> = renamed.split('\n').collect();
    lines.insert(36, "");
    assert_eq!(desk.text(), lines.join("\n"));
    assert!(desk.view.settled());
}

/// Whatever closes the change, the indent goes out in the change's own group before that.
#[test]
fn an_indent_goes_out_before_its_change_closes() {
    type Closing<'a> = (&'a str, &'a dyn Fn(&mut View));
    let click = Input::Click(Pointer { row: 1, column: 1 });
    let ways: [Closing; 6] = [
        ("escape", &|view| press(view, "escape")),
        ("j k", &|view| press(view, "j k")),
        ("a click", &|view| view.take(click.clone())),
        ("a move", &|view| run(view, "move up")),
        ("an undo", &|view| press(view, "ctrl-z")),
        ("a redo", &|view| run(view, "redo")),
    ];
    for (name, closes_it) in ways {
        let mut view = view_with_an_indent_given();

        closes_it(&mut view);
        assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT, "{name}");
        assert_eq!(view.next_request(), None, "{name}");
        view.take(typed(vec![replacing(2, (4, 6), "")]));

        assert_eq!(view.blocks()[0].text, "  a\n\nb\n", "{name}");
        let document = "main".to_string();
        let next = match name {
            "an undo" => Some(Request::Undo { document }),
            "a redo" => Some(Request::Redo { document }),
            _ => None,
        };
        assert_eq!(view.next_request(), next, "{name}");
        if next.is_some() {
            view.take(refused("nothing_to_do"));
        }
        assert!(view.settled(), "{name}");
        run(&mut view, "insert_text x");
        assert_eq!(edit_and_group_asked(&mut view).2, None, "{name}");
    }
}

/// The count of an undo is not lost while the indent goes out.
#[test]
fn an_undo_while_typing_takes_the_whole_change_back() {
    let mut desk = desk_after("  a\nb\n", 0, "A x escape o ctrl-z");
    assert_eq!(desk.text(), "  ax\nb\n");
    assert_eq!(desk.view.context("mode"), Some("insert"));

    desk.press("escape o");
    run(&mut desk.view, "count_digit 2");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "  a\nb\n");
}

#[test]
fn a_click_that_waits_behind_a_new_line() {
    let mut desk = Desk::on_text("  a\nb\nc\n");

    desk.press_with_the_reply_held("o");
    desk.view.take(Input::Click(Pointer { row: 3, column: 0 }));
    desk.press_with_the_reply_held("x escape");
    desk.let_the_reply_come();
    assert_typed(&desk, "  a\n\nb\nxc\n", "  a\n\nb\n".len(), "normal");

    desk.press("u");
    assert_eq!(desk.text(), "  a\n\nb\nc\n");
    desk.press("u");
    assert_eq!(desk.text(), "  a\nb\nc\n");
}

/// The window still shows the indent when its end is clicked, on a last line that has no line end.
#[test]
fn a_click_on_an_indent_that_is_going_out() {
    let mut desk = desk_after("b\n  a", 0, "j c c");
    desk.press_with_the_reply_held("escape");
    desk.view.take(Input::Click(Pointer { row: 2, column: 2 }));
    desk.let_the_reply_come();

    desk.press("i x");
    assert_eq!(desk.text(), "b\nx\n");
}

#[test]
fn a_drag_from_a_given_indent_keeps_its_selection() {
    let mut desk = desk_after("  a\nb\n", 0, "o");

    desk.view.take(Input::Drag(Pointer { row: 1, column: 1 }));
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "  a\n\nb\n");
    assert_eq!(anchor_and_head(&desk.view), (4, 1));
    assert_eq!(desk.view.context("mode"), Some("visual"));
}

/// The row of `z` makes a line and types on it, and the second of these is refused.
#[test]
fn a_row_that_a_refusal_ends_leaves_no_indent() {
    let mut view = view_of_blocks_with_mapping(NEW_LINES, vec![block(1, "  a\nb\n")]);
    press(&mut view, "z");
    edit_asked(&mut view);
    view.take(typed(vec![change(1, 3, "\n  ")]));
    assert_eq!(edit_asked(&mut view).1, "x");
    view.take(refused("outside_the_block"));

    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);
    assert_eq!(view.status(), "no.");
    view.take(typed(vec![replacing(2, (4, 6), "")]));

    assert!(view.settled());
    assert_eq!(view.status(), "no.");
    assert_eq!(view.blocks()[0].text, "  a\n\nb\n");
}

/// An action that cannot run ends its row, and what is left of that row does not run later.
#[test]
fn a_row_that_cannot_go_on_leaves_no_indent() {
    let mut view = view_of_blocks_with_mapping(NEW_LINES, vec![block(1, "  a\nb\n")]);
    press(&mut view, "Z");
    edit_asked(&mut view);
    view.take(typed(vec![change(1, 3, "\n  ")]));

    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);
    view.take(typed(vec![replacing(2, (4, 6), "")]));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "prompt_accept cannot run now");
}

/// Somebody else changed what is there, and the blanks stay.
#[test]
fn an_indent_that_may_not_be_taken_out_is_let_be() {
    let mut view = view_with_an_indent_given();
    press(&mut view, "escape i q");
    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);
    view.take(refused("text_changed"));

    assert_that_the_q_is_typed_next(&mut view);
}

/// An agent took a block out, or somebody typed in another window, so the core has closed the group of the `o`. The
/// blanks go out all the same, in a group of their own, as a letter typed then would go in. The core is asked once more
/// and not a third time.
#[test]
fn an_indent_whose_group_was_closed_goes_out_in_a_group_of_its_own() {
    let mut view = view_with_an_indent_given();
    press(&mut view, "escape i q");
    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);
    view.take(refused("group_closed"));

    let (range, text, _) = TAKEN_OUT;
    assert_eq!(edit_and_group_asked(&mut view), (range, text, None));
    view.take(refused("group_closed"));

    assert_that_the_q_is_typed_next(&mut view);
}

/// Nobody is told of a refusal, and the `q` that waited is an undo of its own.
fn assert_that_the_q_is_typed_next(view: &mut View) {
    assert_eq!(view.status(), "main  1 block");
    let (_, text, group) = edit_and_group_asked(view);
    assert_eq!((text.as_str(), group), ("q", None));
}

/// On a core: an agent takes out the block that it brought, between the `O` and the `escape`. That closes the group of
/// the `O`, and no line of blanks is left all the same.
#[test]
fn an_indent_goes_out_where_an_agent_took_a_block_out_meanwhile() {
    let mut desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    let text = desk.text();
    let why = "says when this was written";
    let brought = desk
        .core
        .agent_brings(SYSTEM_CLOCK_PATH, START_OF_2026, why);
    desk.press("j j O");
    let with_a_line_of =
        |blanks: &str| text.replace("self.time\n", &format!("self.time\n{blanks}\n"));
    assert_eq!(desk.text(), with_a_line_of("        "));

    desk.core.agent_takes_out_the_block(brought);
    desk.press("escape");

    assert_eq!(desk.text(), with_a_line_of(""));
}

#[test]
fn a_push_while_an_indent_goes_out() {
    let mut view = view_with_an_indent_given();
    press(&mut view, "escape");
    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);

    let (above, own) = (change(2, 0, "oo"), replacing(3, (6, 8), ""));
    view.take(pushed(above.clone()));
    view.take(typed(vec![above, own]));

    assert_eq!(view.blocks()[0].text, "oo  a\n\nb\n");
    assert_eq!(head(&view), 6);
    assert!(view.settled());
}

/// What somebody else types on the line is not the view's to take out.
#[test]
fn a_push_on_the_line_of_a_given_indent() {
    for (at, text, asked) in [
        (4, "c", None),
        (5, "c", None),
        (5, " ", None),
        (6, "c", None),
        // This makes a line above it.
        (4, "c\n", Some((6, 8))),
        (7, "c", Some((4, 6))),
    ] {
        let mut view = view_with_an_indent_given();
        view.take(pushed(change(2, at, text)));
        press(&mut view, "escape");

        let edits = view.next_request().and_then(edits_in);
        let range = edits.map(|edits| edits[0].range);
        assert_eq!(range, asked, "{text:?} at {at}");
    }
}

/// The document is read again when a change is missed. Where the text up to the indent is not as it was,
/// nothing says where the indent is now, and it stays.
#[test]
fn an_indent_in_a_document_that_is_read_again() {
    for (text, asked) in [
        (GIVEN, Some((4, 6))),
        ("  a\n  \nbcd\n", Some((4, 6))),
        ("\n  a\n  \nb\n", None),
    ] {
        let mut view = view_with_an_indent_given();
        view.take(pushed(change(5, 0, "o")));
        assert_eq!(view.next_request(), Some(text_of_main()));
        view.take(document(vec![block_after(5, text)]));
        press(&mut view, "escape");

        let edits = view.next_request().and_then(edits_in);
        let range = edits.map(|edits| edits[0].range);
        assert_eq!(range, asked, "{text:?}");
    }
}

/// The reply that brings the new line has a gap, so the head and the indent wait for the document.
#[test]
fn a_new_line_whose_reply_has_a_gap() {
    let mut view = view_of_blocks_with_mapping(NEW_LINES, vec![block(1, "  a\nb\n")]);
    press(&mut view, "o escape");
    edit_asked(&mut view);
    view.take(typed(vec![change(3, 3, "\n  ")]));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block_after(3, GIVEN)]));

    assert_eq!(edit_and_group_asked(&mut view), TAKEN_OUT);
}

#[test]
fn what_leaves_the_line_and_the_change_alone_leaves_the_indent() {
    let mut desk = desk_after("  a\nb\n", 0, "o");
    run(&mut desk.view, "show_keys");
    run(&mut desk.view, "show_keys");
    desk.view.take(Input::Wheel { rows: 1 });
    run(&mut desk.view, "ask_action");
    desk.press("escape x escape");

    assert_eq!(desk.text(), "  a\n  x\nb\n");
    assert_eq!(edits_sent(&desk).len(), 2);
}

/// `ctrl-o` makes a line while typing. The head leaves the one before, whose indent goes, and the
/// change stays open.
#[test]
fn a_new_line_from_one_that_holds_only_its_indent() {
    let mut desk = desk_after("  a\nb\n", 0, "o ctrl-o x escape");
    assert_eq!(desk.text(), "  a\n\n  x\nb\n");

    desk.press("u");
    assert_eq!(desk.text(), "  a\nb\n");
}

/// A line of blanks is changed with no edit at all, so taking them out is the first of the change.
#[test]
fn a_change_of_a_line_of_blanks_gives_it_its_indent() {
    let mut view = view_of_blocks_with_mapping(NEW_LINES, vec![block(1, "  \n  b\nc\n")]);

    press(&mut view, "c c");
    assert_eq!(view.next_request(), None);
    press(&mut view, "escape");

    assert_eq!(
        edit_and_group_asked(&mut view),
        ((0, 2), String::new(), None)
    );
    view.take(typed(vec![replacing(1, (0, 2), "")]));
    assert!(view.settled());

    let desk = desk_after("  \n  b\nc\n", 0, "c c x escape");
    assert_eq!(desk.text(), "  x\n  b\nc\n");
}

#[test]
fn a_count_makes_one_line() {
    let desk = desk_after("  a\n", 2, "3 o x escape");

    assert_eq!(desk.text(), "  a\n  x\n");
    assert_eq!(desk.view.context("count"), Some("none"));
}

#[test]
fn an_operator_is_only_given_up_by_the_keys_that_begin_typing() {
    for keys in ["d A", "d I", "d o", "d O", "y o", "c A"] {
        let desk = desk_after("  a b\n", 2, keys);

        assert_typed(&desk, "  a b\n", 2, "normal");
        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{keys}");
        assert!(edits_sent(&desk).is_empty(), "{keys}");
    }
}
