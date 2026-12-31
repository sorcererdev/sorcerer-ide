//! The tree of the files as it is painted: at the left edge, with the text in what it leaves of the window. Each window has
//! 19 rows above the status row, and the core has `src/platform/adapters/fixed_clock.rs`.
#![cfg(target_os = "macos")]

mod support;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px, size,
};
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::built_in_themes::flatwhite;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::{Painted, PaintedSide};
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use sorcerer_ide_window::theme::Palette;
use support::{
    A_PATH, Answers, TestCore, character_width, click, is_near, last_painted,
    moving_window_of_20_rows, next_frame, text_of_the_last_row, window_of_20_rows,
};

fn side(painted: &Painted) -> &PaintedSide {
    painted.side.as_ref().expect("the tree is painted")
}

/// The texts of the tree's rows, without their marks.
fn rows(painted: &Painted) -> Vec<&str> {
    let rows = side(painted).rows.iter();
    rows.map(|run| run.text.as_str()).collect()
}

fn palette_of(painted: &Painted) -> Palette {
    let theme = flatwhite::theme();
    let palettes = [theme.light, theme.dark];
    let used = |palette: &Palette| palette.background == painted.background;
    palettes.into_iter().find(used).unwrap()
}

fn give_width(width: Pixels, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(width, LINE_HEIGHT * 20.));
    cx.run_until_parked();
}

/// The longest row of text that is painted, in characters.
fn longest_line(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> usize {
    let painted = last_painted(window, cx);
    let shown = painted.frame.rows.iter().zip(&painted.rows);
    let lines = shown.filter(|(row, _)| matches!(row, Row::Line { .. }));
    lines
        .map(|(_, runs)| runs.iter().map(|run| run.text.chars().count()).sum())
        .max()
        .expect("some line is painted")
}

#[gpui::test]
fn the_tree_is_painted_at_the_left_and_the_text_has_what_it_leaves(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    let alone = last_painted(&window, cx);

    cx.simulate_keystrokes("space e");

    let painted = last_painted(&window, cx);
    assert!(is_near(side(&painted).width, column * 32.));
    assert_eq!(rows(&painted)[1], "   ▾ platform");
    assert_eq!(text_of_the_last_row(&painted), A_PATH);
    let band = &painted.bands[0].span;
    assert!(is_near(band.to_x, px(800.) - side(&painted).width));

    cx.simulate_keystrokes("q");
    assert_eq!(last_painted(&window, cx), alone);
}

#[gpui::test]
fn no_painted_row_of_text_is_wider_than_what_the_tree_leaves(cx: &mut TestAppContext) {
    let core = TestCore::holding(&format!("{}\n", "a word ".repeat(60)).repeat(5));
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    cx.simulate_keystrokes("space e");

    for (columns, of_the_tree) in [(120, 32), (90, 30), (24, 8)] {
        give_width(MARGIN + column * (columns as f32 + 0.5), cx);

        let painted = last_painted(&window, cx);
        assert!(is_near(side(&painted).width, column * of_the_tree as f32));
        let longest = longest_line(&window, cx);
        assert!(longest <= columns - of_the_tree, "{columns}: {longest}");
        assert!(longest + 10 > columns - of_the_tree, "{columns}: {longest}");
    }
}

#[gpui::test]
fn the_row_with_the_trees_cursor_has_the_stronger_band_and_the_text_no_cursor(
    cx: &mut TestAppContext,
) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space e g g j");

    let painted = last_painted(&window, cx);
    let band = side(&painted).band.as_ref().expect("a band");
    assert_eq!(band.color, palette_of(&painted).header_band_here);
    assert_eq!(band.span.row, 1);
    assert_eq!(band.span.to_x, side(&painted).width);
    assert_eq!(painted.cursor, None);
}

#[gpui::test]
fn a_row_that_stands_back_is_in_the_color_of_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.disk.write("target/a.log", "one\n");
    core.disk.ignore("target");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space e g g h");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let colors: Vec<_> = side(&painted).rows.iter().map(|run| run.color).collect();
    assert_eq!(colors, [palette.header, palette.status]);
}

#[gpui::test]
fn opening_and_closing_the_tree_slides_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    for keys in ["space e", "l", "j", "k", "q"] {
        cx.simulate_keystrokes(keys);

        let painted = last_painted(&window, cx);
        assert_eq!(painted.text_away, px(0.), "{keys}");
        assert!(painted.rows_beside.is_empty(), "{keys}");
        assert_eq!(painted.cursor_corners, None, "{keys}");
        assert!(!next_frame(std::time::Duration::ZERO, cx), "{keys}");
    }
}

/// Only its rows wait for the core, and no key waits for them.
#[gpui::test]
fn the_tree_is_in_the_first_paint_after_its_key(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = std::sync::Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    link.answers(Answers::WhenBrought);

    cx.simulate_keystrokes("space e");
    let painted = last_painted(&window, cx);
    assert!(rows(&painted).is_empty());
    assert_eq!(painted.cursor, None);

    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(rows(&last_painted(&window, cx))[0], " ▾ src");
}

/// The letters of a Chinese name are not exactly two spaces wide, so blanks behind it would not lead to a column.
#[gpui::test]
fn the_marks_stand_in_one_column_whatever_the_names_are(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.disk.write("漢字の名前.rs", "fn one() {}\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);

    cx.simulate_keystrokes("space e G cmd-enter");

    let painted = last_painted(&window, cx);
    let named = rows(&painted);
    let row = named.iter().position(|row| row.contains("漢字"));
    let marks = &side(&painted).marks;
    assert!(marks.iter().any(|mark| Some(mark.row) == row));
    assert!(marks.len() > 1, "of the folders too");
    for mark in marks {
        assert!(is_near(mark.x, column * 30.), "{mark:?}");
    }
}

#[gpui::test]
fn the_list_of_keys_has_the_whole_width_below_the_tree(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    for name in 'a'..='z' {
        core.disk.write(&format!("{name}.txt"), "one\n");
    }
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space e");
    assert_eq!(rows(&last_painted(&window, cx)).len(), 19);

    cx.simulate_keystrokes("space");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();

    let painted = last_painted(&window, cx);
    assert!(painted.frame.key_rows > 0, "the menu is open");
    assert_eq!(rows(&painted).len(), 19 - painted.frame.key_rows);
}

#[gpui::test]
fn a_press_left_of_the_text_is_a_click_beside_on_that_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.disk.write("docs/a.md", "# One\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space e");
    let width = side(&last_painted(&window, cx)).width;
    assert_eq!(rows(&last_painted(&window, cx))[..2], [" ▸ docs", " ▾ src"]);

    click(cx, point(px(3.), LINE_HEIGHT * 0.5));
    assert_eq!(
        rows(&last_painted(&window, cx))[..2],
        [" ▾ docs", "   ▸ a.md"]
    );

    click(cx, point(width - px(1.), LINE_HEIGHT * 0.5));
    let closed = last_painted(&window, cx);
    assert_eq!(rows(&closed)[0], " ▸ docs");

    for row in [18.5, 19.5] {
        click(cx, point(px(3.), LINE_HEIGHT * row));
        assert_eq!(last_painted(&window, cx), closed, "{row}");
    }
}

/// The text takes the whole width again, so the hand that is still down selects nothing.
#[gpui::test]
fn a_press_on_the_text_beside_the_tree_goes_to_the_character_under_it(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    cx.simulate_keystrokes("space e");
    let width = side(&last_painted(&window, cx)).width;

    let at = point(width + MARGIN + column * 4.5, LINE_HEIGHT * 5.5);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());

    let painted = last_painted(&window, cx);
    assert_eq!(painted.side, None);
    let cursor = painted.frame.cursor.as_ref().expect("the text has it");
    assert_eq!((cursor.row, cursor.column), (5, 4));

    let elsewhere = at + point(column * 3., LINE_HEIGHT * 2.);
    cx.simulate_mouse_move(elsewhere, MouseButton::Left, Modifiers::default());
    assert_eq!(last_painted(&window, cx), painted);
}

/// The first press closed the tree, and the text went to the left under the hand. A hand that was still means one place.
#[gpui::test]
fn a_double_click_on_the_text_beside_the_tree_is_one_click(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let column = character_width(&window, cx);
    cx.simulate_keystrokes("space e");
    let width = side(&last_painted(&window, cx)).width;
    let at = point(width + MARGIN + column * 4.5, LINE_HEIGHT * 5.5);

    click_number(1, at, cx);
    let once = last_painted(&window, cx);
    for count in [2, 3] {
        click_number(count, at, cx);
        assert_eq!(last_painted(&window, cx), once, "{count}");
    }

    let place = |painted: &Painted| painted.frame.cursor.as_ref().map(|at| (at.row, at.column));
    assert_eq!(place(&once), Some((5, 4)));
    let elsewhere = point(MARGIN + column * 6.5, LINE_HEIGHT * 5.5);
    click_number(1, elsewhere, cx);
    assert_eq!(place(&last_painted(&window, cx)), Some((5, 6)));
    click_number(2, at, cx);
    assert_ne!(place(&last_painted(&window, cx)), Some((5, 6)), "as ever");
}

/// Presses the left button and lets it go, as the click of this number at one place.
fn click_number(count: usize, position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position,
        click_count: count,
        ..MouseDownEvent::default()
    });
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_wheel_moves_what_the_pointer_is_over(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    for name in 'a'..='z' {
        core.disk.write(&format!("{name}.txt"), "one\n");
    }
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space e g g");
    let before = last_painted(&window, cx);
    let width = side(&before).width;

    turn_the_wheel(width - px(1.), cx);
    let tree_moved = last_painted(&window, cx);
    assert_eq!(rows(&tree_moved)[..10], rows(&before)[2..12]);
    assert_eq!(tree_moved.frame.rows, before.frame.rows);

    turn_the_wheel(width + px(1.), cx);
    let text_moved = last_painted(&window, cx);
    assert_eq!(rows(&text_moved), rows(&tree_moved));
    assert_ne!(text_moved.frame.rows, before.frame.rows);
}

/// Two rows down, with the pointer so far from the left.
fn turn_the_wheel(from_the_left: Pixels, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: point(from_the_left, LINE_HEIGHT * 1.5),
        delta: ScrollDelta::Pixels(point(px(0.), -LINE_HEIGHT * 2.)),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_start_page_is_in_the_middle_of_what_the_tree_leaves(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let colors = Box::new(GrammarColors::new());
    let view = View::opening(None, colors, default_mapping());
    let (window, cx) = window_of_20_rows(core.settled(view), cx);
    let alone = last_painted(&window, cx).start_page_x.expect("the page");

    cx.simulate_keystrokes("space e");

    let painted = last_painted(&window, cx);
    let beside = painted.start_page_x.expect("the page");
    assert!(is_near(alone - beside, side(&painted).width / 2.));
}
