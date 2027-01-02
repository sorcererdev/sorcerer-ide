//! The header of what an agent works at glows, a light goes over it, and its clock counts. Nothing of this is painted while
//! nobody is at work or the window is not in front.
#![cfg(target_os = "macos")]

mod support;

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, Pixels, TestAppContext, VisualTestContext, px};
use sorcerer_ide_window::built_in_themes::flatwhite;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::glowing::light_at;
use sorcerer_ide_window::theme::Palette;
use support::at_work::{
    Moves, are_now, come_back, comes_to_rest, frame_after, is_told_of_the_task, leave, question,
    text_of_lines, wait, window_at_work,
};
use support::{TestCore, is_near, last_painted, text_of, text_of_the_last_row};

/// The window's width, which a header has too with no tree beside it.
const WIDTH: Pixels = px(800.);

/// The palette of the window of a test, whose system is set to light.
fn palette() -> Palette {
    flatwhite::theme().light
}

fn light(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<Range<Pixels>> {
    last_painted(window, cx).light
}

/// The header on row 0 as it was painted last.
fn first_header(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> String {
    text_of(&last_painted(window, cx).rows[0])
}

fn status(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> String {
    text_of_the_last_row(&last_painted(window, cx))
}

/// Counts from now on how often the window asks to be painted.
fn paints_asked(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    cx.update(|_, cx| {
        cx.observe(window, move |_, _| counted.set(counted.get() + 1))
            .detach();
    });
    count
}

/// 10 seconds pass: no frame is asked for, and nothing is painted.
fn assert_all_is_still(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) {
    let paints = paints_asked(window, cx);
    for _ in 0..100 {
        assert!(!frame_after(100, cx));
    }
    assert_eq!(paints.get(), 0);
}

/// In 3 seconds there are 3 paints, and no frame is asked for.
fn assert_it_is_painted_once_in_a_second(
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
) {
    let paints = paints_asked(window, cx);
    for _ in 0..30 {
        assert!(!frame_after(100, cx));
    }
    assert_eq!(paints.get(), 3);
}

#[gpui::test]
fn the_header_of_what_is_at_work_has_colors_of_its_own(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work"), question(2, "at_work")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::Yes, cx);

    let painted = last_painted(&window, cx);

    // The cursor is in the first of the two.
    assert_eq!(painted.bands.len(), 2);
    for band in &painted.bands {
        assert_eq!(band.color, palette().at_work_band());
        let runs = painted.rows[band.span.row].iter();
        let mut letters = runs.filter(|run| run.text != "✦");
        assert!(letters.all(|run| run.color == palette().at_work()));
    }
}

#[gpui::test]
fn what_is_not_at_work_has_the_colors_of_any_header(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "done"), question(2, "done")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::Yes, cx);

    let painted = last_painted(&window, cx);

    let colors: Vec<_> = painted.bands.iter().map(|band| band.color).collect();
    let expected = [palette().header_band_here, palette().header_band];
    assert_eq!(colors, expected);
    assert_eq!(painted.light, None);
}

#[test]
fn the_light_comes_from_the_left_and_goes_out_at_the_right() {
    let begins = light_at(Duration::ZERO, WIDTH);
    assert!(begins.end <= px(0.), "{begins:?}");

    let half_way = light_at(Duration::from_millis(1_300), WIDTH);
    assert!(is_near(half_way.start, WIDTH * 0.495), "{half_way:?}");
    assert!(is_near(half_way.end - half_way.start, WIDTH * 0.45));

    let ends = light_at(Duration::from_millis(2_599), WIDTH);
    assert!(ends.start >= WIDTH, "{ends:?}");
    assert_eq!(light_at(Duration::from_millis(2_600), WIDTH), begins);
}

#[gpui::test]
fn the_light_goes_over_the_header_from_frame_to_frame(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    assert_eq!(light(&window, cx), Some(light_at(Duration::ZERO, WIDTH)));

    for passed in [100, 200, 300] {
        assert!(frame_after(100, cx));
        let expected = light_at(Duration::from_millis(passed), WIDTH);
        assert_eq!(light(&window, cx), Some(expected));
    }
}

#[gpui::test]
fn the_clock_counts_at_the_end_of_the_header(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    let header = first_header(&window, cx);
    assert!(header.starts_with("✦ question"), "{header}");
    assert!(header.ends_with("  0:04"), "{header}");

    for _ in 0..10 {
        frame_after(100, cx);
    }

    let header = first_header(&window, cx);
    assert!(header.ends_with("  0:05"), "{header}");
}

#[gpui::test]
fn with_movement_off_the_clock_counts_and_no_light_goes(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::No, cx);
    assert_eq!(light(&window, cx), None);
    let band = last_painted(&window, cx).bands[0].color;
    assert_eq!(band, palette().at_work_band());

    assert_it_is_painted_once_in_a_second(&window, cx);

    let header = first_header(&window, cx);
    assert!(header.ends_with("  0:07"), "{header}");
}

/// The status row still counts, and nothing else is to be painted.
#[gpui::test]
fn out_of_sight_it_asks_for_no_frame(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work"), text_of_lines(2, 60)];
    let (window, link, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    is_told_of_the_task(1, &link, cx);
    cx.simulate_keystrokes("shift-g");
    comes_to_rest(cx);
    assert_eq!(light(&window, cx), None);

    let before = status(&window, cx);
    let paints = paints_asked(&window, cx);
    for _ in 0..30 {
        assert!(!frame_after(100, cx));
    }

    assert_ne!(status(&window, cx), before);
    // 3 for the clock, and the star turns 5 times at most.
    assert!((3..=8).contains(&paints.get()), "{}", paints.get());
}

#[gpui::test]
fn with_nobody_at_work_all_is_still(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, _, cx) = window_at_work(&core, vec![question(1, "done")], Moves::Yes, cx);

    assert_all_is_still(&window, cx);
}

#[gpui::test]
fn a_window_that_is_left_is_still_until_the_person_is_back(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work")];
    let (window, _, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    frame_after(700, cx);

    leave(cx);
    // The frame that was asked for before still comes.
    frame_after(8, cx);

    assert_eq!(light(&window, cx), None);
    assert_all_is_still(&window, cx);

    come_back(cx);
    let header = first_header(&window, cx);
    assert!(header.ends_with("  0:14"), "{header}");
    assert!(light(&window, cx).is_some());
    assert!(frame_after(8, cx));
}

#[gpui::test]
fn all_is_still_once_the_last_agent_has_ended(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work")];
    let (window, link, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    frame_after(700, cx);

    are_now(1, vec![question(1, "done")], &link, cx);
    wait(1_000, cx);
    comes_to_rest(cx);

    assert_eq!(light(&window, cx), None);
    assert_all_is_still(&window, cx);
}
