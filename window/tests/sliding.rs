//! The text slides when a person scrolls, and only then. Each window has 19 rows for text over version A of
//! `fixed_clock.rs`, 39 rows with its header, and the clock is moved by hand.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px,
};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use support::{
    A_PATH, TestCore, VERSION_A, click, cursor_painted, frames_until_it_rests, last_painted,
    moving_window_of_20_rows, next_frame, on_row, window_of_20_rows,
};

/// The rows of half a window of 19.
const HALF: f32 = 9.;

/// The rows drawn beside the frame, by the row each would be on, and what they say.
fn beside(painted: &Painted) -> Vec<(i64, &str)> {
    let rows = painted.rows_beside.iter();
    rows.map(|beside| (beside.row, beside.text.as_str()))
        .collect()
}

/// Line `number` of version A, from 1.
fn line(number: usize) -> &'static str {
    VERSION_A.lines().nth(number - 1).unwrap()
}

/// The number of the line with the cursor.
fn line_with_the_cursor(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> usize {
    let row = cursor_painted(window, cx).row;
    match &last_painted(window, cx).frame.rows[row] {
        Row::Line { line, .. } => *line,
        other => panic!("not a line: {other:?}"),
    }
}

fn wheel_down(rows: f32) -> ScrollEvent {
    ScrollEvent {
        position: on_row(1, px(1.)),
        delta: ScrollDelta::Pixels(point(px(0.), -LINE_HEIGHT * rows)),
        ..ScrollEvent::default()
    }
}

/// The lines that leave are drawn above those that come, and all of them where they were at first.
#[gpui::test]
fn half_a_window_down_slides_the_text_up(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("ctrl-d");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.text_away, LINE_HEIGHT * HALF);
    let leaving: Vec<(i64, &str)> = (1..=9).map(|at| (at as i64 - 9, line(at))).collect();
    assert_eq!(beside(&painted), leaving);
    assert!(matches!(painted.frame.rows[0], Row::Header { .. }));

    assert!(next_frame(Duration::from_millis(126), cx));
    let later = last_painted(&window, cx);
    assert!(later.text_away < painted.text_away);
    assert!(beside(&later).len() <= beside(&painted).len());

    frames_until_it_rests(cx);
    let at_rest = last_painted(&window, cx);
    assert_eq!((at_rest.text_away, beside(&at_rest)), (px(0.), vec![]));
    assert_eq!(
        at_rest.rows, painted.rows,
        "the rows had their places from the start"
    );
}

#[gpui::test]
fn half_a_window_up_slides_it_down(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("ctrl-d");
    frames_until_it_rests(cx);

    cx.simulate_keystrokes("ctrl-u");

    let painted = last_painted(&window, cx);
    let way = LINE_HEIGHT * HALF;
    // The first paint comes a moment after the last one.
    assert!(painted.text_away < px(2.) - way && painted.text_away >= -way);
    let leaving: Vec<(i64, &str)> = (19..=27).map(|at| (at as i64, line(at))).collect();
    assert_eq!(beside(&painted), leaving);
}

/// `G` in a document of 300 lines. The line above the last screen was never painted, so its row is empty.
#[gpui::test]
fn of_a_far_way_one_row_slides(cx: &mut TestAppContext) {
    let text: String = (1..=300).map(|line| format!("// {line}\n")).collect();
    let core = TestCore::holding(&text);
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("shift-g");

    let painted = last_painted(&window, cx);
    assert_eq!((painted.text_away, beside(&painted)), (LINE_HEIGHT, vec![]));
}

/// 60 rows a second for a second: the text is behind, and never by more than a screen.
#[gpui::test]
fn turns_of_the_wheel_add_up(cx: &mut TestAppContext) {
    let text: String = (1..=300).map(|line| format!("// {line}\n")).collect();
    let core = TestCore::holding(&text);
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    let mut farthest = px(0.);
    for _ in 0..60 {
        cx.simulate_event(wheel_down(1.));
        next_frame(Duration::from_micros(16_667), cx);
        farthest = farthest.max(last_painted(&window, cx).text_away);
    }

    assert!(farthest > LINE_HEIGHT * 5. && farthest < LINE_HEIGHT * 19.);
    assert!(frames_until_it_rests(cx) > 0);
    assert_eq!(last_painted(&window, cx).frame.scrolled, 60);
}

/// Line 12 is still drawn on row 12. A line that is leaving is no more in the frame, so the click goes to the
/// nearest that is.
#[gpui::test]
fn a_click_lands_on_the_line_that_is_seen(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    for (row, clicked) in [(12, 12), (18, 18), (5, 10)] {
        let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
        cx.simulate_keystrokes("ctrl-d");

        click(cx, on_row(row, px(1.)));

        assert_eq!(line_with_the_cursor(&window, cx), clicked, "row {row}");
    }
}

/// The wheel has turned and nothing was painted since: the person clicked what they saw.
#[gpui::test]
fn a_click_before_the_wheel_is_painted_lands_on_the_line_that_is_seen(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.update(|window, cx| {
        let pressed = MouseDownEvent {
            button: MouseButton::Left,
            position: on_row(14, px(1.)),
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(wheel_down(9.).to_platform_input(), cx);
        window.dispatch_event(pressed.to_platform_input(), cx);
    });

    assert_eq!(line_with_the_cursor(&window, cx), 14);
}

/// The cursor is on line 36, and an agent puts a line in above it: the window goes along at once.
#[gpui::test]
fn a_change_of_the_text_slides_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = moving_window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("shift-g");
    frames_until_it_rests(cx);

    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    link.bring_the_next_change();
    cx.run_until_parked();
    assert_eq!(last_painted(&window, cx).text_away, px(0.));

    cx.simulate_keystrokes("o");
    assert_eq!(last_painted(&window, cx).text_away, px(0.));
}

/// The panel opens while the text slides. Neither it nor its cursor moves, and the text is in place behind it.
#[gpui::test]
fn a_panel_over_the_text_is_in_its_place_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("ctrl-d");
    assert!(last_painted(&window, cx).text_away > px(0.));

    for keys in ["space r", "j", "tab", "ctrl-d", "ctrl-u", "q"] {
        cx.simulate_keystrokes(keys);
        let painted = last_painted(&window, cx);
        assert_eq!(painted.frame.panel.is_some(), keys != "q", "{keys}");
        assert_eq!(
            (painted.text_away, beside(&painted)),
            (px(0.), vec![]),
            "{keys}"
        );
        // One frame can still be on its way, asked for before the panel came. It asks for no other.
        next_frame(Duration::ZERO, cx);
        assert!(!next_frame(Duration::ZERO, cx), "{keys}");
    }
}

/// `enter` in the panel goes to the change, on a line that was not in the window before.
#[gpui::test]
fn the_text_a_panel_goes_to_is_in_its_place_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space r j enter");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.frame.panel, None);
    assert!(painted.frame.scrolled > 0, "the window has moved");
    assert_eq!(painted.text_away, px(0.));
}

/// The list takes its rows from the text, and gives them back, at once.
#[gpui::test]
fn a_list_that_opens_does_not_slide(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space ?");
    let painted = last_painted(&window, cx);
    assert!(painted.frame.key_rows > 0);
    assert_eq!((painted.text_away, beside(&painted)), (px(0.), vec![]));

    cx.simulate_keystrokes("space ?");
    assert_eq!(last_painted(&window, cx), before);
}

#[gpui::test]
fn at_rest_no_frame_is_asked_for(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    assert!(!next_frame(Duration::ZERO, cx));

    cx.simulate_keystrokes("ctrl-d");
    // About 0.7 seconds of a display with 120 frames a second.
    let frames = frames_until_it_rests(cx);
    assert!((60..100).contains(&frames), "{frames}");
    assert!(!next_frame(Duration::from_secs(1), cx));
    assert_eq!(last_painted(&window, cx).text_away, px(0.));
}

#[gpui::test]
fn with_the_movement_off_the_text_is_in_its_place_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("ctrl-d");

    let painted = last_painted(&window, cx);
    assert_eq!((painted.text_away, beside(&painted)), (px(0.), vec![]));
    assert!(!next_frame(Duration::ZERO, cx));
}
