//! The distances of what moves, by themselves: no window, and no clock but the steps that a test gives. A row is 20
//! pixels high and a column 8 wide. The window has 19 rows for text.
#![cfg(target_os = "macos")]

use std::time::Duration;

use gpui::{Bounds, Pixels, Point, point, px, size};
use sorcerer_ide_window::away::Away;
use sorcerer_ide_window::moving::{CursorHome, CursorIsOn, Homes, Moving};
use sorcerer_ide_window::timings::{GLIDE, LONGEST_STEP, SHORT_GLIDE, SLIDE};

const ROW: f32 = 20.;
const COLUMN: f32 = 8.;

/// A paint that comes at once: nothing has moved on by itself.
const AT_ONCE: Duration = Duration::ZERO;

/// The time between two frames of a display with 120 a second.
const A_FRAME: Duration = Duration::from_micros(8_333);

/// Where things belong once `scrolled` rows were scrolled, with a block for a cursor on `row` and `column`.
fn homes(scrolled: i64, row: usize, column: usize) -> Homes {
    let cursor = cursor_home(row, column, COLUMN, CursorIsOn::TheText);
    Homes {
        cursor: Some(cursor),
        ..homes_without_a_cursor(scrolled)
    }
}

fn homes_without_a_cursor(scrolled: i64) -> Homes {
    Homes {
        scrolled: Some(scrolled),
        rows: 19,
        cursor: None,
        column: px(COLUMN),
    }
}

/// The same with the cursor as a bar at the end of the prompt.
fn homes_in_the_prompt(scrolled: i64) -> Homes {
    Homes {
        cursor: Some(cursor_home(19, 5, 2., CursorIsOn::TheStatusRow)),
        ..homes_without_a_cursor(scrolled)
    }
}

fn cursor_home(row: usize, column: usize, width: f32, on: CursorIsOn) -> CursorHome {
    let origin = point(px(column as f32 * COLUMN), px(row as f32 * ROW));
    CursorHome {
        bounds: Bounds::new(origin, size(px(width), px(ROW))),
        on,
    }
}

/// The four corners as they are drawn, moving or not, from the top left one round with the clock.
fn drawn(moving: &Moving) -> [Point<Pixels>; 4] {
    let at_rest = || {
        let bounds = moving.cursor_bounds().expect("a cursor");
        [
            bounds.origin,
            bounds.top_right(),
            bounds.bottom_right(),
            bounds.bottom_left(),
        ]
    };
    moving.cursor_corners().unwrap_or_else(at_rest)
}

/// `moving` with the same homes for `count` frames more.
fn after_frames(moving: Moving, homes: &Homes, count: usize) -> Moving {
    (0..count).fold(moving, |moving, _| moving.after(homes.clone(), A_FRAME))
}

fn assert_near(one: Pixels, other: f32) {
    assert!((one - px(other)).abs() < px(0.01), "{one:?} is not {other}");
}

fn assert_same_places(one: [Point<Pixels>; 4], other: [Point<Pixels>; 4]) {
    for (one, other) in one.iter().zip(&other) {
        assert_near(one.x, other.x.into());
        assert_near(one.y, other.y.into());
    }
}

// --- One distance ----------------------------------------------------------------------------------

#[test]
fn half_the_way_is_done_after_0_42_of_a_length() {
    let away = Away::of(px(200.)).after(SLIDE.mul_f32(0.42), SLIDE);

    assert!((away.distance() - px(100.)).abs() < px(1.), "{away:?}");
}

#[test]
fn two_steps_of_8_ms_are_one_of_16() {
    let step = Duration::from_millis(8);
    let start = Away::of(px(200.));

    let two = start.after(step, SLIDE).after(step, SLIDE);

    assert_near(
        start.after(step * 2, SLIDE).distance(),
        two.distance().into(),
    );
}

#[test]
fn a_distance_comes_to_rest_at_0_and_one_with_no_length_at_once() {
    let away = Away::of(px(200.));

    assert!(!away.after(SLIDE, SLIDE).is_at_rest());
    assert_eq!(away.after(SLIDE * 3, SLIDE), Away::default());
    assert_eq!(away.after(A_FRAME, Duration::ZERO), Away::default());
}

// --- The text --------------------------------------------------------------------------------------

#[test]
fn scrolled_text_is_drawn_where_it_was_and_comes_to_its_place() {
    let homes = homes_without_a_cursor(10);
    let moving = Moving::at_rest(homes_without_a_cursor(0)).after(homes.clone(), AT_ONCE);
    assert_near(moving.text_away(), 10. * ROW);

    let half_way = after_frames(moving, &homes, 15);
    assert!(half_way.text_away() > px(80.) && half_way.text_away() < px(120.));

    let at_rest = after_frames(half_way, &homes, 90);
    assert_eq!(at_rest.text_away(), px(0.));
    assert!(at_rest.is_at_rest());
}

#[test]
fn text_that_was_not_scrolled_does_not_move() {
    let moving = Moving::at_rest(homes(4, 3, 0)).after(homes(4, 3, 0), AT_ONCE);

    assert!(moving.is_at_rest());
}

#[test]
fn a_second_scroll_adds_up_and_one_back_takes_away() {
    let begun =
        Moving::at_rest(homes_without_a_cursor(0)).after(homes_without_a_cursor(3), LONGEST_STEP);
    let left = begun.text_away();

    let on = begun.clone().after(homes_without_a_cursor(6), AT_ONCE);
    let back = begun.after(homes_without_a_cursor(0), AT_ONCE);

    assert_near(on.text_away() - left, 3. * ROW);
    assert_near(left - back.text_away(), 3. * ROW);
}

/// 19 rows are a screen. The distance is held to that, however often a person scrolls.
#[test]
fn many_scrolls_leave_a_screen_of_rows_to_slide() {
    let moving = (1..=5).fold(
        Moving::at_rest(homes_without_a_cursor(0)),
        |moving, times| moving.after(homes_without_a_cursor(times * 10), AT_ONCE),
    );

    assert_near(moving.text_away(), 19. * ROW);
}

#[test]
fn of_a_way_longer_than_a_screen_the_last_row_slides() {
    let start = Moving::at_rest(homes_without_a_cursor(100));

    let down = start.clone().after(homes_without_a_cursor(120), AT_ONCE);
    let up = start.after(homes_without_a_cursor(0), AT_ONCE);

    assert_near(down.text_away(), ROW);
    assert_near(up.text_away(), -ROW);
}

/// The list left the text 9 rows, and no other was painted. Of 10 rows to go one was never seen, also once the list has
/// closed. 9 rows slide from there as they do anywhere.
#[test]
fn from_an_open_list_a_screen_is_the_rows_it_left() {
    let beside_a_list = Homes {
        rows: 10,
        ..homes_without_a_cursor(0)
    };
    let start = Moving::at_rest(beside_a_list);

    let far = start.clone().after(homes_without_a_cursor(10), AT_ONCE);
    let near = start.after(homes_without_a_cursor(9), AT_ONCE);

    assert_near(far.text_away(), ROW);
    assert_near(near.text_away(), 9. * ROW);
}

/// A panel stands over the text: what is scrolled behind it, or while it closes, was not on the screen.
#[test]
fn text_that_was_not_on_the_screen_is_drawn_in_its_place() {
    let behind_a_panel = Homes {
        scrolled: None,
        ..homes_without_a_cursor(0)
    };
    let sliding = Moving::at_rest(homes(0, 5, 0)).after(homes(5, 5, 0), AT_ONCE);

    let covered = sliding.after(behind_a_panel, AT_ONCE);
    assert!(covered.is_at_rest());
    let shown_again = covered.after(homes(9, 7, 0), AT_ONCE);
    assert!(shown_again.is_at_rest());
    assert!(
        Moving::default()
            .after(homes(7, 3, 0), AT_ONCE)
            .is_at_rest()
    );
}

// --- The cursor ------------------------------------------------------------------------------------

/// Whatever changes where things belong, the first paint after it draws the cursor where it was.
#[test]
fn a_cursor_whose_place_changes_does_not_jump() {
    let start = homes(0, 5, 10);
    let into_the_prompt = homes_in_the_prompt(0);
    let half_a_window_down = homes(10, 5, 10);
    for to in [homes(0, 9, 2), into_the_prompt, half_a_window_down] {
        let begun = Moving::at_rest(homes(0, 5, 0)).after(start.clone(), LONGEST_STEP);
        let before = drawn(&begun);

        let moving = begun.after(to, AT_ONCE);

        assert!(!moving.is_at_rest());
        assert_same_places(drawn(&moving), before);
    }
}

/// The wheel takes the cursor's line up by 3 rows, and the cursor with it, exactly, in each frame.
#[test]
fn a_cursor_stays_at_its_line_as_the_wheel_turns() {
    let homes = homes(3, 7, 4);
    let mut moving = Moving::at_rest(self::homes(0, 10, 4)).after(homes.clone(), AT_ONCE);
    for _ in 0..60 {
        moving = moving.after(homes.clone(), A_FRAME);

        assert_eq!(
            moving.cursor_corners(),
            None,
            "it has no distance of its own"
        );
        let row = moving.cursor_bounds().unwrap().origin.y;
        assert_near(row - moving.text_away(), 7. * ROW);
    }
}

/// Its line comes in from below the last row, and the cursor waits for it there.
#[test]
fn a_cursor_is_held_within_the_rows_of_text() {
    let moving = Moving::at_rest(homes(0, 18, 0)).after(homes(9, 18, 0), AT_ONCE);
    assert_near(moving.cursor_bounds().unwrap().origin.y, 18. * ROW);

    let moving = Moving::at_rest(homes(9, 1, 0)).after(homes(0, 1, 0), AT_ONCE);
    assert_near(moving.cursor_bounds().unwrap().origin.y, ROW);
}

#[test]
fn the_front_corners_lead_and_the_back_ones_come_after() {
    let to = homes(0, 5, 40);
    let start = Moving::at_rest(homes(0, 5, 0)).after(to.clone(), AT_ONCE);

    let [top_left, top_right, bottom_right, bottom_left] = drawn(&after_frames(start, &to, 6));

    assert!(top_right.x - top_left.x > px(5. * COLUMN), "it stretches");
    assert_eq!(top_right.x, bottom_right.x);
    assert_eq!(top_left.x, bottom_left.x);

    let down = homes(0, 15, 40);
    let start = Moving::at_rest(to).after(down.clone(), AT_ONCE);
    let [top_left, _, _, bottom_left] = drawn(&after_frames(start, &down, 6));
    assert!(bottom_left.y - top_left.y > px(2. * ROW));
}

/// A letter typed: 15 % of its column is left in the first paint after a rest, and nothing after three frames
/// of a display with 60 a second.
#[test]
fn a_short_glide_is_soon_over() {
    let to = homes(0, 5, 1);

    let first = Moving::at_rest(homes(0, 5, 0)).after(to.clone(), Duration::from_secs(9));
    let left = px(COLUMN) - drawn(&first)[0].x;
    assert!(left > px(1.) && left < px(1.5), "{left:?}");

    assert!(
        first
            .after(to.clone(), SHORT_GLIDE)
            .after(to, SHORT_GLIDE)
            .is_at_rest()
    );
}

/// Three columns are no short glide, and nor is a column on the way from another row.
#[test]
fn a_glide_is_short_by_what_is_left_of_the_way() {
    let three_columns = homes(0, 5, 3);
    let start = Moving::at_rest(homes(0, 5, 0)).after(three_columns.clone(), AT_ONCE);
    assert!(!start.after(three_columns, SHORT_GLIDE).is_at_rest());

    let next_row = homes(0, 6, 0);
    let a_column_on = homes(0, 6, 1);
    let moving = Moving::at_rest(homes(0, 5, 0))
        .after(next_row, A_FRAME)
        .after(a_column_on.clone(), A_FRAME);
    assert!(!after_frames(moving, &a_column_on, 6).is_at_rest());
}

#[test]
fn a_cursor_out_of_sight_is_forgotten_and_comes_back_in_its_place() {
    let moving = Moving::at_rest(homes(0, 5, 0)).after(homes(0, 9, 9), AT_ONCE);

    let gone = moving.after(homes_without_a_cursor(0), AT_ONCE);
    assert_eq!(gone.cursor_bounds(), None);
    assert_eq!(gone.cursor_corners(), None);

    assert!(gone.after(homes(0, 2, 2), AT_ONCE).is_at_rest());
}

#[test]
fn everything_comes_to_rest_where_it_belongs() {
    let to = homes(9, 14, 30);
    let moving = Moving::at_rest(homes(0, 5, 0)).after(to.clone(), AT_ONCE);

    let at_rest = after_frames(moving, &to, 120);

    assert!(at_rest.is_at_rest());
    assert_eq!(at_rest.cursor_corners(), None);
    assert_eq!(
        at_rest.cursor_bounds(),
        to.cursor.map(|cursor| cursor.bounds)
    );
    assert!(GLIDE < SLIDE, "the cursor is there before the text");
}
