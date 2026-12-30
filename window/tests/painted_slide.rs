//! What is painted of a text that slides, as the window gave it to be drawn: all but the letters, whose places GPUI
//! does not tell. Each window has 19 rows for text over version A of `fixed_clock.rs`.
#![cfg(target_os = "macos")]

mod support;

use std::time::Duration;

use gpui::{
    Bounds, EntityInputHandler, ScaledPixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px,
};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use support::{
    A_PATH, TestCore, frames_until_it_rests, last_painted, moving_window_of_20_rows, next_frame,
    on_row, window_of_20_rows,
};

/// The top, the left, the right and the bottom of what is seen of one filled part, in hundredths of a pixel, and its
/// color.
type PartSeen = (i64, i64, i64, i64, String);

/// Every filled part that was painted, but for what lies outside its clip.
fn parts_seen(cx: &mut VisualTestContext) -> Vec<PartSeen> {
    let quads = cx.update(|window, _| window.painted_quads());
    let mut seen: Vec<PartSeen> = quads
        .iter()
        .map(|quad| {
            let bounds = quad.bounds.intersect(&quad.content_mask.bounds);
            part_seen(bounds, format!("{:?}", quad.background))
        })
        .filter(|(top, left, right, bottom, _)| top < bottom && left < right)
        .collect();
    seen.sort();
    seen
}

fn part_seen(bounds: Bounds<ScaledPixels>, color: String) -> PartSeen {
    let hundredths = |at: ScaledPixels| (f64::from(at) * 100.).round() as i64;
    (
        hundredths(bounds.top()),
        hundredths(bounds.left()),
        hundredths(bounds.right()),
        hundredths(bounds.bottom()),
        color,
    )
}

fn turn_the_wheel_down(rows: f32, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: on_row(1, px(1.)),
        delta: ScrollDelta::Pixels(point(px(0.), -LINE_HEIGHT * rows)),
        ..ScrollEvent::default()
    });
}

/// Paints once more, as the clock has moved on since the last paint: the next paint then comes with no time in between.
fn paint_now(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A turn of the wheel leaves the colors of code, the matches, the marks to review, the selection and the cursor where
/// they were at first, those of the rows that leave too. In the end they are where a still window paints them.
#[gpui::test]
fn what_is_behind_the_letters_slides_with_them(on: &mut TestAppContext, off: &mut TestAppContext) {
    let cores = [TestCore::with_version_a(), TestCore::with_version_a()];
    for core in &cores {
        core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    }
    let (moving, on) = moving_window_of_20_rows(cores[0].settled_view(A_PATH), on);
    let (_still, off) = window_of_20_rows(cores[1].settled_view(A_PATH), off);
    // Near the top the wheel turns down. At the bottom, with the agent's line and a color behind code, it turns up.
    let (top, bottom) = ("g g 1 5 shift-g v j", "shift-g 2 4 shift-g v j");
    for (place, rows) in [(top, 9.), (bottom, -5.), (top, 7.), (bottom, -11.)] {
        for cx in [&mut *on, &mut *off] {
            cx.simulate_keystrokes("escape / t i m e enter");
            cx.simulate_keystrokes(place);
            frames_until_it_rests(cx);
        }
        paint_now(on);
        let before = parts_seen(on);
        assert_eq!(before, parts_seen(off));
        let painted = last_painted(&moving, on);
        assert_eq!(before.len(), parts_told(&painted), "none is missing");
        assert!(!painted.found.is_empty() && !painted.selected.is_empty());
        let has_a_mark_and_a_color = !painted.margin.is_empty() && !painted.tints.is_empty();
        assert_eq!(has_a_mark_and_a_color, place == bottom);

        turn_the_wheel_down(rows, on);
        turn_the_wheel_down(rows, off);

        assert_eq!(parts_seen(on), before, "the first paint, {rows} rows");
        assert_ne!(parts_seen(off), before);
        frames_until_it_rests(on);
        assert_eq!(parts_seen(on), parts_seen(off), "at rest, {rows} rows");
    }
}

/// How many filled parts are to be seen of `painted`: the background, the cursor, the bands and the marks, and what
/// is behind the text.
fn parts_told(painted: &Painted) -> usize {
    let on_the_rows = painted.bands.len() + painted.margin.len();
    let behind_the_text = painted.tints.len() + painted.found.len() + painted.selected.len();
    2 + on_the_rows + behind_the_text
}

/// The height of a row in hundredths of a pixel: 20 pixels, on a display that has two for each.
const A_ROW: i64 = 4_000;

/// The filled parts that reach into the first row, with its header, or the status row.
fn parts_on_the_rows_that_stay(cx: &mut VisualTestContext) -> Vec<PartSeen> {
    let mut seen = parts_seen(cx);
    seen.retain(|(top, _, _, bottom, _)| *top < A_ROW || *bottom > 19 * A_ROW);
    seen
}

/// The rows that come and those that leave are clipped at the header and at the status row, in every frame of the way.
#[gpui::test]
fn no_row_slides_over_the_header_or_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("/ t i m e enter g g 1 0 shift-g");
    frames_until_it_rests(cx);
    let at_rest = parts_on_the_rows_that_stay(cx);

    for rows in [9., -9.] {
        turn_the_wheel_down(rows, cx);
        while next_frame(Duration::from_millis(16), cx) {
            assert_eq!(parts_on_the_rows_that_stay(cx), at_rest, "{rows} rows");
        }
    }
}

/// The wheel turns while an accent is being composed on line 10. The ground that covers the line under it goes along.
#[gpui::test]
fn a_composition_rides_with_its_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("1 0 shift-g i");
    cx.update(|system_window, cx| {
        window.update(cx, |document, cx| {
            document.replace_and_mark_text_in_range(None, "´", None, system_window, cx);
        });
    });
    frames_until_it_rests(cx);
    paint_now(cx);
    let row = |cx: &mut VisualTestContext| {
        let painted = last_painted(&window, cx);
        painted.composition.expect("it is still open").row
    };
    assert_eq!(row(cx), 10);
    let before = parts_seen(cx);

    turn_the_wheel_down(3., cx);

    assert_eq!(row(cx), 7);
    assert_eq!(parts_seen(cx), before);
}
