//! The cursor glides to its next place, and the letters never wait for it. Each window has 19 rows for text, and the
//! clock is moved by hand.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use gpui::{Bounds, Entity, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use support::{
    A_PATH, TestCore, click, frames_until_it_rests, is_near, last_painted,
    moving_window_of_20_rows, next_frame, on_row, row_painted, window_of_20_rows,
};

/// The four corners as they were painted last. A cursor in its place has those of its place in the frame.
fn corners(painted: &Painted) -> [Point<Pixels>; 4] {
    painted.cursor_corners.unwrap_or_else(|| place_of(painted))
}

/// The corners of the place where the frame has the cursor, with the text at rest.
fn place_of(painted: &Painted) -> [Point<Pixels>; 4] {
    let cursor = painted.cursor.as_ref().expect("the cursor is shown");
    let origin = point(cursor.x, LINE_HEIGHT * cursor.row as f32);
    let place = Bounds::new(origin, size(cursor.width, LINE_HEIGHT));
    [
        place.origin,
        place.top_right(),
        place.bottom_right(),
        place.bottom_left(),
    ]
}

fn are_near(some: [Point<Pixels>; 4], others: [Point<Pixels>; 4]) -> bool {
    let is_near = |(one, other): (Point<Pixels>, Point<Pixels>)| {
        is_near(one.x, other.x) && is_near(one.y, other.y)
    };
    some.into_iter().zip(others).all(is_near)
}

/// Presses `keys` one moment after the last paint, and gives what was painted before that and first after it.
fn painted_around(
    keys: &str,
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
) -> (Painted, Painted) {
    let before = last_painted(window, cx);
    cx.simulate_keystrokes(keys);
    (before, last_painted(window, cx))
}

/// 5 rows down: it is drawn where it was at first, then stretched, and at last in its place, as it is without movement.
#[gpui::test]
fn the_cursor_glides_to_another_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    let (before, first) = painted_around("5 j", &window, cx);
    assert_eq!(first.cursor.as_ref().map(|cursor| cursor.row), Some(6));
    assert!(are_near(corners(&first), place_of(&before)));

    next_frame(Duration::from_millis(30), cx);
    let [top_left, _, _, bottom_left] = corners(&last_painted(&window, cx));
    assert!(bottom_left.y - top_left.y > LINE_HEIGHT * 1.5);

    // About 0.35 seconds of a display with 120 frames a second.
    let frames = frames_until_it_rests(cx);
    assert!((20..60).contains(&frames), "{frames}");
    let last = last_painted(&window, cx);
    assert_eq!(last.cursor_corners, None);
    assert_eq!((last.cursor, last.rows), (first.cursor, first.rows));
}

#[gpui::test]
fn it_glides_into_the_prompt_and_back(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    let (in_the_text, first) = painted_around(":", &window, cx);
    assert_eq!(first.cursor.as_ref().map(|cursor| cursor.row), Some(19));
    assert!(are_near(corners(&first), place_of(&in_the_text)));
    next_frame(Duration::from_millis(30), cx);
    frames_until_it_rests(cx);

    // The frame that found it at rest has moved the clock on, so the first paint is a step on its way.
    let (in_the_prompt, back) = painted_around("escape", &window, cx);
    assert_eq!(back.cursor.as_ref().map(|cursor| cursor.row), Some(1));
    let (from, now) = (place_of(&in_the_prompt)[0], corners(&back)[0]);
    assert!(now.y <= from.y && now.y > from.y - LINE_HEIGHT * 3.);
}

/// The block narrows to a bar in the same way, and within 0.15 seconds.
#[gpui::test]
fn a_block_becomes_a_bar_in_a_short_glide(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    let (before, first) = painted_around("i", &window, cx);

    let cursor = first.cursor.as_ref().expect("the cursor is shown");
    assert_eq!(cursor.shape, CursorShape::Bar);
    assert!(are_near(corners(&first), place_of(&before)));
    assert!(frames_until_it_rests(cx) < 18);
}

/// The letter and its place are in the first paint. Only the cursor is a moment behind.
#[gpui::test]
fn a_typed_letter_is_in_the_first_paint(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");
    frames_until_it_rests(cx);

    let (before, first) = painted_around("x", &window, cx);

    assert_eq!(row_painted(1, &window, cx), "xone");
    assert!(corners(&first)[0].x < place_of(&first)[0].x);
    assert!(corners(&first)[0].x >= place_of(&before)[0].x);
}

/// `ctrl-d` takes the cursor 9 lines down with the text: it goes with its line, and both arrive.
#[gpui::test]
fn it_rides_with_the_text(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    let (before, first) = painted_around("ctrl-d", &window, cx);
    assert!(first.text_away > px(0.));
    assert!(are_near(corners(&first), place_of(&before)));

    frames_until_it_rests(cx);
    let last = last_painted(&window, cx);
    assert_eq!((last.cursor_corners, last.text_away), (None, px(0.)));
}

/// 11 rows down and some characters across: all four corners start from where the cursor was.
#[gpui::test]
fn a_click_far_away_is_drawn_from_where_the_cursor_was(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);

    click(cx, on_row(12, px(60.)));

    let first = last_painted(&window, cx);
    assert_eq!(first.cursor.as_ref().map(|cursor| cursor.row), Some(12));
    assert!(are_near(corners(&first), place_of(&before)));
}

/// The panel has no cursor of this kind. When it closes, the one in the text is there at once.
#[gpui::test]
fn it_is_gone_behind_a_panel_and_back_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("5 j");
    assert!(last_painted(&window, cx).cursor_corners.is_some());

    cx.simulate_keystrokes("space r");
    let behind = last_painted(&window, cx);
    assert_eq!((behind.cursor, behind.cursor_corners), (None, None));

    cx.simulate_keystrokes("q");
    let back = last_painted(&window, cx);
    assert!(back.cursor.is_some());
    assert_eq!(back.cursor_corners, None);
}

/// An agent puts a line in above the cursor. The text has it at once, and the cursor glides one row down.
#[gpui::test]
fn it_goes_with_its_line_when_the_text_changes_above_it(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = moving_window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("shift-g k");
    frames_until_it_rests(cx);
    let row = |painted: &Painted| painted.cursor.as_ref().expect("it is shown").row;
    let before = last_painted(&window, cx);

    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    link.bring_the_next_change();
    cx.run_until_parked();

    let first = last_painted(&window, cx);
    assert_eq!((row(&before), row(&first)), (17, 18));
    assert_eq!(first.text_away, px(0.));
    assert!(first.cursor_corners.is_some());
}

#[gpui::test]
fn with_the_movement_off_the_cursor_is_in_its_place_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("5 j");

    assert_eq!(last_painted(&window, cx).cursor_corners, None);
    assert!(!next_frame(Duration::ZERO, cx));
}
