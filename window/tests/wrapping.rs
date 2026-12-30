//! Lines that are too long for the window: it tells the view how many columns fit, and paints the rows that come back.
//! In a window of 9 columns a row holds 7 cells, and a row of code that goes on begins with two blanks.
#![cfg(target_os = "macos")]

mod support;

use std::time::Duration;

use gpui::{Entity, EntityInputHandler, Pixels, TestAppContext, VisualTestContext, px, size};
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use support::{
    A_PATH, TestCore, character_width, click, cursor_painted, is_near, last_painted,
    moving_window_of_20_rows, next_frame, on_row, row_painted, text_of, window_of_20_rows,
};

/// Gives the window a width that so many columns fit in, and half of one more.
fn give_columns(
    columns: usize,
    window: &Entity<DocumentWindow>,
    column: Pixels,
    cx: &mut VisualTestContext,
) {
    let width = MARGIN + column * (columns as f32 + 0.5);
    cx.simulate_resize(size(width, LINE_HEIGHT * 20.));
    cx.run_until_parked();
    assert_eq!(columns_asked(window, cx), columns);
}

fn columns_asked(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> usize {
    window.read_with(cx, |window, _| window.columns_asked())
}

/// `count` lines of 40 words.
fn long_lines(count: usize) -> String {
    let words: Vec<String> = (1..=40).map(|word| format!("w{word}")).collect();
    format!("{}\n", words.join(" ")).repeat(count)
}

#[gpui::test]
fn the_view_is_told_the_columns_that_fit(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    assert_eq!(columns_asked(&window, cx), 101, "of 800 pixels");
    cx.simulate_resize(size(px(3.), LINE_HEIGHT * 20.));
    cx.run_until_parked();

    assert_eq!(columns_asked(&window, cx), 0, "of less than the margin");
}

#[gpui::test]
fn a_long_line_is_painted_on_several_rows(cx: &mut TestAppContext) {
    let core = TestCore::holding("one two three four\nfive\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    assert_eq!(row_painted(1, &window, cx), "one two three four");

    give_columns(9, &window, column, cx);

    let rows: Vec<String> = (1..=4).map(|row| row_painted(row, &window, cx)).collect();
    assert_eq!(rows, ["one two ", "  three ", "  four", "five"]);
}

#[gpui::test]
fn no_painted_row_is_wider_than_the_window(cx: &mut TestAppContext) {
    let core = TestCore::holding(&long_lines(5));
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);

    for columns in [101, 60, 12] {
        give_columns(columns, &window, column, cx);

        let painted = last_painted(&window, cx);
        let lines = painted.frame.rows.iter().zip(&painted.rows);
        let texts: Vec<String> = lines
            .filter(|(row, _)| matches!(row, Row::Line { .. }))
            .map(|(_, runs)| text_of(runs))
            .collect();
        assert!(texts.len() > 5, "{columns}: some line has two rows");
        for text in texts {
            assert!(text.chars().count() < columns, "{columns}: {text}");
        }
    }
}

#[gpui::test]
fn a_click_on_a_row_that_goes_on_puts_the_cursor_there(cx: &mut TestAppContext) {
    let core = TestCore::holding("one two three four\nfive\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    give_columns(9, &window, column, cx);

    click(cx, on_row(2, column * 3.5));
    let on_the_h = cursor_painted(&window, cx);
    click(cx, on_row(3, column * 0.5));
    let in_the_blanks = cursor_painted(&window, cx);

    assert_eq!(on_the_h.row, 2);
    assert!(is_near(on_the_h.x, column * 3.));
    assert_eq!(in_the_blanks.row, 3);
    assert!(is_near(in_the_blanks.x, column * 2.), "on the `f`");
}

/// With the movement on, a new width brings no movement of the text, and the row with the cursor stays.
#[gpui::test]
fn a_new_width_moves_no_row_with_the_cursor_and_slides_nothing(cx: &mut TestAppContext) {
    let core = TestCore::holding(&long_lines(30));
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    cx.simulate_keystrokes("1 5 shift-g");
    support::frames_until_it_rests(cx);
    let before = last_painted(&window, cx);
    let row = before.cursor.as_ref().unwrap().row;

    for columns in [40, 25, 90] {
        give_columns(columns, &window, column, cx);

        let painted = last_painted(&window, cx);
        assert_eq!(painted.cursor.unwrap().row, row, "{columns}");
        assert_eq!(painted.frame.scrolled, before.frame.scrolled, "{columns}");
        assert_eq!(painted.text_away, px(0.), "{columns}");
        assert_eq!(painted.rows_beside, Vec::new(), "{columns}");
    }
}

/// Nobody has moved the cursor, so it does not glide to where its character is drawn now.
#[gpui::test]
fn a_new_width_has_the_cursor_in_its_place_at_once(cx: &mut TestAppContext) {
    let core = TestCore::holding(&long_lines(30));
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    cx.simulate_keystrokes("1 0 shift-g 7 0 l");
    support::frames_until_it_rests(cx);
    let before = cursor_painted(&window, cx);

    give_columns(40, &window, column, cx);

    let painted = last_painted(&window, cx);
    assert!(!is_near(painted.cursor.unwrap().x, before.x));
    assert_eq!(painted.cursor_corners, None);
}

/// The movement is on and no time passes: the word is on its new row, and the cursor behind it, in the paint that the
/// key brings.
#[gpui::test]
fn a_letter_that_wraps_a_word_is_in_the_first_paint(cx: &mut TestAppContext) {
    let core = TestCore::holding("one two\nx\n");
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    give_columns(9, &window, column, cx);
    cx.simulate_keystrokes("shift-a");
    next_frame(Duration::ZERO, cx);

    cx.simulate_keystrokes("s");

    let painted = last_painted(&window, cx);
    let rows: Vec<String> = painted.rows[1..4].iter().map(|row| text_of(row)).collect();
    assert_eq!(rows, ["one ", "  twos", "x"]);
    assert_eq!(painted.text_away, px(0.));
    let cursor = painted.cursor.unwrap();
    assert_eq!((cursor.row, cursor.shape), (2, CursorShape::Bar));
    assert!(is_near(cursor.x, column * 6.));
}

/// The text is at the edge, and what is composed there begins further left: its end and the bar are seen.
#[gpui::test]
fn a_composition_at_the_edge_is_seen_whole(cx: &mut TestAppContext) {
    let core = TestCore::holding("one two\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    give_columns(9, &window, column, cx);
    cx.simulate_keystrokes("shift-a");
    let before = cursor_painted(&window, cx);
    assert!(is_near(before.x, column * 7.));

    cx.update(|system, cx| {
        window.update(cx, |document, cx| {
            document.replace_and_mark_text_in_range(None, "abcde", None, system, cx);
        });
    });
    cx.run_until_parked();

    let painted = last_painted(&window, cx);
    let (open, cursor) = (painted.composition.unwrap(), painted.cursor.unwrap());
    let room = column * 9.5;
    assert_eq!((open.row, open.text.as_str()), (1, "abcde"));
    assert!(open.x < before.x);
    assert!(is_near(open.x + open.width, cursor.x));
    // The system gives a window whole pixels.
    let past_the_bar = room - (cursor.x + cursor.width);
    assert!(past_the_bar.abs() < px(1.), "{past_the_bar:?}");
}
