//! The indentation that all lines of a block share: it is not drawn, and the cursor, the selections, the
//! motions and the objects take the text as it is drawn.

mod support;

use sorcerer_ide::protocol::messages::{WireBlock, WireBlockChange, WireEdit};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::by_hand::{block_after, list_changed, pushed, replacing, typed};
use support::keys::assert_typed;
use support::{Desk, block, head, press, put_the_head_at, view_of_blocks_with_mapping};

/// The built-in mapping, with the two keys that leave typing for the person who asked for this.
const KEYS: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

/// A method as a block shows it: its lines share four blanks, and the empty one has none.
const METHOD: &str = "    fn now() {\n        1\n\n    }\n";

/// Where things are in it: the `f`, the `1`, the empty line and the `}`.
const F: usize = 4;
const ONE: usize = 23;
const EMPTY: usize = 25;
const CLOSING: usize = 30;

fn view_of(text: &str) -> View {
    view_of_blocks_with_mapping(KEYS, vec![block(1, text)])
}

/// The view of [`METHOD`] with the cursor at `byte`.
fn method_at(byte: usize) -> View {
    let mut view = view_of(METHOD);
    put_the_head_at(&mut view, byte);
    view
}

/// The desk after `keys` are pressed at the byte `at` of `text`.
fn desk_after(text: &str, at: usize, keys: &str) -> Desk {
    let mut desk = Desk::with_mapping(KEYS, text).at(at);
    desk.press(keys);
    desk
}

/// The text of each line as it is drawn, top first.
fn drawn(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line { runs, .. } => Some(runs.into_iter().map(|run| run.text).collect()),
        Row::Header { .. } => None,
    })
    .collect()
}

/// The columns that are selected on each line, top first: from where, and up to where.
fn selected(view: &View) -> Vec<Vec<(usize, usize)>> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line { selected, .. } => {
            Some(selected.iter().map(|one| (one.start, one.end)).collect())
        }
        Row::Header { .. } => None,
    })
    .collect()
}

/// The row and the column that the cursor is drawn at.
fn cursor(view: &View) -> (usize, usize) {
    let cursor = view.frame().cursor.unwrap();
    (cursor.row, cursor.column)
}

// --- What is drawn ---

#[test]
fn a_block_is_drawn_from_the_left_edge() {
    for (text, lines) in [
        (METHOD, vec!["fn now() {", "    1", "", "}"]),
        (
            "\tfn a() {\r\n\t\t1\r\n\t}\r\n",
            vec!["fn a() {", "    1", "}"],
        ),
        // Only the run that is the same in all lines is hidden. A tab is drawn from the edge.
        ("\t  a\n\t    b\n", vec!["a", "  b"]),
        ("\t a\n\t\tb\n", vec![" a", "    b"]),
        ("\ta\n    b\n", vec!["    a", "    b"]),
        // A line at column 0 leaves nothing to hide.
        ("    a\nb\n", vec!["    a", "b"]),
        // Lines of blanks do not count, and lose what they have of it.
        ("    a\n  \n      \n    b\n", vec!["a", "", "  ", "b"]),
        // With no other lines, it is what they share.
        ("  \n    \n", vec!["", "  "]),
        ("", vec![""]),
    ] {
        assert_eq!(drawn(&view_of(text)), lines, "{text:?}");
    }
}

#[test]
fn the_cursor_begins_at_the_left_edge() {
    let view = view_of(METHOD);

    assert_eq!((head(&view), cursor(&view)), (F, (1, 0)));
}

// --- Moving ---

#[test]
fn the_left_edge_is_the_start_of_a_line() {
    for keys in ["0", "^", "h h h h h h h h h h"] {
        let mut view = method_at(10);
        press(&mut view, keys);
        assert_eq!((head(&view), cursor(&view)), (F, (1, 0)), "{keys}");
    }
    let mut view = method_at(10);
    press(&mut view, "I");
    run_left(&mut view);
    assert_eq!((head(&view), cursor(&view)), (F, (1, 0)));
}

/// `left` where a person types, a few times over.
fn run_left(view: &mut View) {
    for _ in 0..3 {
        support::run(view, "move left");
    }
}

#[test]
fn a_column_is_counted_from_the_left_edge() {
    let mut view = method_at(F);
    let mut places = Vec::new();
    for _ in 0..3 {
        press(&mut view, "j");
        places.push((head(&view), cursor(&view)));
    }
    assert_eq!(places, [(19, (2, 0)), (EMPTY, (3, 0)), (CLOSING, (4, 0))]);

    let mut view = method_at(F + 4);
    press(&mut view, "j");
    assert_eq!((head(&view), cursor(&view)), (ONE, (2, 4)));
    press(&mut view, "j j k k k");
    assert_eq!((head(&view), cursor(&view)), (F + 4, (1, 4)));
}

/// The blanks at the edge of a line below are no word that a motion stops in.
#[test]
fn words_begin_at_the_left_edge_too() {
    let mut view = method_at(ONE);
    press(&mut view, "w");
    assert_eq!(head(&view), EMPTY);
    press(&mut view, "w");
    assert_eq!(head(&view), CLOSING);
    press(&mut view, "b b");
    assert_eq!(head(&view), ONE);
}

/// These have fewer blanks than are hidden, or other ones.
#[test]
fn a_blank_line_shorter_than_what_is_hidden_is_reached_at_column_0() {
    let text = "        a\n  \n        b\n";
    for (keys, row, byte) in [("j", 2, 12), ("j j", 3, 21), ("j j k", 2, 12)] {
        let mut view = view_of(text);
        press(&mut view, keys);
        assert_eq!((head(&view), cursor(&view)), (byte, (row, 0)), "{keys}");
    }
    let mut view = view_of(text);
    view.take(Input::Click(Pointer { row: 2, column: 5 }));
    assert_eq!((head(&view), cursor(&view)), (12, (2, 0)));
}

#[test]
fn a_click_goes_by_what_is_drawn() {
    for (row, column, byte) in [
        (1, 0, F),
        (2, 4, ONE),
        (2, 0, 19),
        (3, 7, EMPTY),
        (4, 0, CLOSING),
    ] {
        let mut view = view_of(METHOD);
        view.take(Input::Click(Pointer { row, column }));
        assert_eq!(head(&view), byte, "row {row}, column {column}");
    }
}

// --- Selecting ---

#[test]
fn what_is_selected_is_counted_from_the_left_edge() {
    let none = Vec::new;
    for (at, keys, columns) in [
        (F, "v e", vec![vec![(0, 2)], none(), none(), none()]),
        (F, "v j", vec![vec![(0, 11)], vec![(0, 1)], none(), none()]),
        // The line end is selected, and nothing of the line below.
        (F, "v $", vec![vec![(0, 11)], none(), none(), none()]),
        (F, "V j", vec![vec![(0, 11)], vec![(0, 6)], none(), none()]),
        (
            ONE,
            "v i {",
            vec![none(), vec![(0, 6)], vec![(0, 1)], none()],
        ),
    ] {
        let mut view = method_at(at);
        press(&mut view, keys);
        assert_eq!(selected(&view), columns, "{keys}");
    }
}

#[test]
fn a_copy_leaves_the_cursor_at_the_left_edge() {
    for (at, keys, byte) in [
        (F + 3, "y i {", 19),
        (F + 3, "V j y", F),
        (ONE, "V k y", F + 4),
        (F + 3, "y y", F + 3),
    ] {
        let mut view = method_at(at);
        press(&mut view, keys);
        assert_eq!(head(&view), byte, "{keys}");
    }
}

// --- Taking out ---

#[test]
fn a_line_that_stays_keeps_what_is_hidden() {
    for (at, keys, left) in [
        (F, "d i w", "     now() {\n        1\n\n    }\n"),
        (F, "d a w", "    now() {\n        1\n\n    }\n"),
        (F + 3, "d 0", "    now() {\n        1\n\n    }\n"),
        (F + 3, "d i {", "    fn now() {\n    }\n"),
        (F + 3, "v i { d", "    fn now() {\n    }\n"),
        (F, "v $ d", "        1\n\n    }\n"),
        // Whole lines are whole lines.
        (F + 3, "j d d", "    fn now() {\n\n    }\n"),
        (F + 3, "j V j d", "    fn now() {\n    }\n"),
    ] {
        assert_eq!(desk_after(METHOD, at, keys).text(), left, "{keys}");
    }
}

/// Its text goes, and with it all that shows what is hidden. What it was holds on.
#[test]
fn a_block_left_with_no_text_keeps_its_place() {
    let mut desk = desk_after("    one\n", F, "c c");
    assert_eq!(cursor(&desk.view), (1, 0));
    desk.press("x escape");
    assert_typed(&desk, "    x\n", F, "normal");
}

/// The line begins with a blank more for a moment, and the block hides no more for it. What is typed goes where
/// the word was.
#[test]
fn a_first_word_that_is_changed_is_typed_in_its_place() {
    for (text, keys, left) in [
        (
            "    const A: u8 = 1;\n",
            "c w static escape",
            "    static A: u8 = 1;\n",
        ),
        (
            "    a b\n        c\n",
            "c w x escape",
            "    x b\n        c\n",
        ),
        ("    a b\n", "i space x escape", "     xa b\n"),
    ] {
        let keys = keys.replace("static", "s t a t i c");
        assert_eq!(desk_after(text, F, &keys).text(), left, "{keys}");
    }
}

// --- What a block goes on hiding ---

/// A view of `    a b` and `    c d`, where the person has taken the `c` out. Its line has five blanks now, and
/// the block hides four.
fn with_a_line_that_starts_with_a_blank() -> View {
    let mut view = view_of("    a b\n    c d\n");
    put_the_head_at(&mut view, 12);
    press(&mut view, "d i w");
    view.next_request();
    view.take(typed(vec![WireBlockChange {
        lines: (1, 2),
        ..replacing(1, (12, 13), "")
    }]));
    assert_eq!(drawn(&view), ["a b", " d"]);
    view
}

/// The lines `lines` of its text after that, as block number `number`.
fn block_of_it(number: u64, lines: (usize, usize), text: &str) -> WireBlock {
    WireBlock {
        number,
        lines,
        ..block_after(1, text)
    }
}

/// The time at which the core divides a block changes nothing of what is seen.
#[test]
fn a_block_that_is_divided_off_goes_on_hiding_what_it_did() {
    let mut view = with_a_line_that_starts_with_a_blank();

    let above = block_of_it(1, (1, 1), "    a b\n");
    let below = block_of_it(2, (2, 2), "     d\n");
    view.take(list_changed(1, &[1, 2], vec![above, below]));
    assert_eq!(drawn(&view), ["a b", " d"]);

    let one_again = block_of_it(1, (1, 2), "    a b\n     d\n");
    view.take(list_changed(2, &[1], vec![one_again]));
    assert_eq!(drawn(&view), ["a b", " d"]);
}

/// Nothing was divided: the block of the whole file shows the line still.
#[test]
fn a_block_that_is_added_hides_what_its_own_lines_share() {
    let mut view = view_of("fn a() {\n    fn b() {}\n}\n");

    let added = WireBlock {
        lines: (2, 2),
        ..block(2, "    fn b() {}\n")
    };
    view.take(list_changed(1, &[1, 2], vec![added]));

    let lines = ["fn a() {", "    fn b() {}", "}", "fn b() {}"];
    assert_eq!(drawn(&view), lines);
}

#[test]
fn a_text_that_was_not_typed_here_has_its_own() {
    let by_an_agent = WireBlockChange {
        author: "agent".to_string(),
        ..replacing(2, (0, 8), "")
    };
    let mut view = with_a_line_that_starts_with_a_blank();
    view.take(pushed(by_an_agent.clone()));
    assert_eq!(drawn(&view), ["d"]);

    // The two in one reply: the agent's first, and then what was typed.
    let mut view = view_of("  a b\n");
    press(&mut view, "d i w");
    view.next_request();
    let changes = vec![
        WireBlockChange {
            author: "agent".to_string(),
            ..replacing(1, (0, 0), "  ")
        },
        replacing(2, (4, 5), ""),
    ];
    view.take(typed(changes));
    assert_eq!(drawn(&view), [" b"]);
}

#[test]
fn an_undo_has_a_block_find_it_anew() {
    let mut desk = desk_after("    a b\n", F, "d i w x");
    assert_eq!(drawn(&desk.view), ["b"]);
    desk.press("u");
    assert_eq!(desk.text(), "     b\n");
    assert_eq!(drawn(&desk.view), ["b"]);
}

// --- What others change ---

/// Change 1 of block 1, by an agent: `edits`, each measured in what the one before left.
fn by_an_agent(edits: &[((usize, usize), &str)]) -> Input {
    let edits = edits.iter().map(|(range, text)| WireEdit {
        range: *range,
        text: text.to_string(),
    });
    pushed(WireBlockChange {
        author: "agent".to_string(),
        edits: edits.collect(),
        ..replacing(1, (0, 0), "")
    })
}

#[test]
fn the_cursor_stays_on_its_character_when_what_is_hidden_changes() {
    for (text, at, edits, left, byte) in [
        // All that is hidden goes, and more comes.
        (
            "    a\n    b\n",
            10,
            vec![((0, 4), ""), ((2, 6), "")],
            "a\nb\n",
            2,
        ),
        (
            "    a\n    b\n",
            10,
            vec![((0, 0), "  "), ((8, 8), "  ")],
            "      a\n      b\n",
            14,
        ),
        // There was nothing to hide, and now there is.
        (
            "a\nb\n",
            2,
            vec![((0, 0), "  "), ((4, 4), "  ")],
            "  a\n  b\n",
            6,
        ),
        // The one line with less goes in.
        (
            "a\n    b\n",
            6,
            vec![((0, 0), "    ")],
            "    a\n    b\n",
            10,
        ),
        ("    a\n    b\n", 10, vec![((0, 4), "")], "a\n    b\n", 6),
    ] {
        for keys in ["escape", "i", "v"] {
            let mut view = view_of(text);
            put_the_head_at(&mut view, at);
            press(&mut view, keys);
            view.take(by_an_agent(&edits));

            assert_eq!(view.blocks()[0].text, left);
            assert_eq!(head(&view), byte, "{keys} {left:?}");
            assert_eq!(view.selections()[0].anchor().byte, byte, "{keys} {left:?}");
        }
    }
}

#[test]
fn a_composition_stays_at_its_character_when_what_is_hidden_changes() {
    let mut view = view_of("a\nbc\n");
    put_the_head_at(&mut view, 2);
    press(&mut view, "i");
    view.take(Input::Composing("´".to_string()));

    view.take(by_an_agent(&[((0, 0), "  "), ((4, 4), "  ")]));

    let frame = view.frame();
    assert_eq!(frame.composition.unwrap().text, "´");
    assert_eq!(cursor(&view), (2, 0));
    assert_eq!(view.line_at_the_head(), Some(("bc".to_string(), 0)));
}

/// The input method is told of the line as it is drawn, and the byte in that.
#[test]
fn the_line_of_a_composition_is_the_one_that_is_drawn() {
    let mut view = method_at(ONE);
    assert_eq!(view.line_at_the_head(), Some(("    1".to_string(), 4)));
    press(&mut view, "j");
    assert_eq!(view.line_at_the_head(), Some((String::new(), 0)));
}
