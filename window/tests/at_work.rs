//! The header of what an agent works at glows, a light goes over it, and its clock counts. Nothing of this is painted while
//! nobody is at work or the window is not in front.
#![cfg(target_os = "macos")]

mod support;

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, Hsla, Pixels, TestAppContext, VisualTestContext, px, size};
use sorcerer_ide_window::built_in_themes::flatwhite;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::glowing::light_at;
use sorcerer_ide_window::lines_pushed::PaintedPush;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use sorcerer_ide_window::theme::Palette;
use support::at_work::{
    Moves, are_now, come_back, comes_to_rest, frame_after, is_told_of_the_task, leave, question,
    reads, says, text_of_lines, wait, window_at_work,
};
use support::{TestCore, TestLink, is_near, last_painted, text_of, text_of_the_last_row};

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

// --- The line that is pushed out, and the glow that fades --------------------------------------------

/// The row of the line that says what the agent does, below the header and the one line of the question.
const LINE: usize = 2;

/// The text on the row of the line, and what goes out there.
fn line_and_what_goes(
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
) -> (String, Vec<PaintedPush>) {
    let painted = last_painted(window, cx);
    (text_of(&painted.rows[LINE]), painted.pushed)
}

/// A window whose agent reads `src/one.rs`, painted once more.
fn window_of_one_that_reads<'a>(
    core: &TestCore,
    moves: Moves,
    cx: &'a mut TestAppContext,
) -> (
    Entity<DocumentWindow>,
    Arc<TestLink>,
    &'a mut VisualTestContext,
) {
    let blocks = vec![question(1, "at_work")];
    let (window, link, cx) = window_at_work(core, blocks, moves, cx);
    reads(1, "src/one.rs", &link, cx);
    frame_after(1_000, cx);
    (window, link, cx)
}

#[gpui::test]
fn a_new_line_pushes_out_the_one_before(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of_one_that_reads(&core, Moves::Yes, cx);
    let before = ("reading src/one.rs".to_string(), vec![]);
    assert_eq!(line_and_what_goes(&window, cx), before);

    reads(1, "src/two.rs", &link, cx);
    frame_after(110, cx);

    let (line, goes) = line_and_what_goes(&window, cx);
    assert_eq!(line, "reading src/two.rs");
    assert_eq!(goes.len(), 1);
    assert_eq!((goes[0].row, &*goes[0].text), (LINE, "reading src/one.rs"));
    assert!((0.01..0.99).contains(&goes[0].gone), "{goes:?}");

    frame_after(110, cx);
    let after = ("reading src/two.rs".to_string(), vec![]);
    assert_eq!(line_and_what_goes(&window, cx), after);
}

/// What the person sees last is what goes: the second line, and no more the first.
#[gpui::test]
fn a_line_that_comes_while_one_goes_begins_anew(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of_one_that_reads(&core, Moves::Yes, cx);
    reads(1, "src/two.rs", &link, cx);
    frame_after(110, cx);

    reads(1, "src/three.rs", &link, cx);
    frame_after(110, cx);

    let (line, goes) = line_and_what_goes(&window, cx);
    assert_eq!(line, "reading src/three.rs");
    assert_eq!(goes.len(), 1);
    assert_eq!(goes[0].text, "reading src/two.rs");
}

#[gpui::test]
fn a_line_gives_way_to_words_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of_one_that_reads(&core, Moves::Yes, cx);

    says(1, "It is a clock.", &link, cx);

    let painted = last_painted(&window, cx);
    assert_eq!(painted.pushed, []);
    let texts: Vec<_> = painted.rows.iter().map(|row| text_of(row)).collect();
    assert!(!texts.contains(&"reading src/one.rs".to_string()));
    assert!(texts.contains(&"It is a clock.".to_string()), "{texts:?}");
}

/// The line is cut at the last column, so in a window of another width it has another text and nobody has said a word.
#[gpui::test]
fn another_width_pushes_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of_one_that_reads(&core, Moves::Yes, cx);
    let long = format!("src/{}.rs", "long".repeat(40));
    reads(1, &long, &link, cx);
    frame_after(1_000, cx);
    let (before, _) = line_and_what_goes(&window, cx);

    cx.simulate_resize(size(px(600.), LINE_HEIGHT * 20.));
    cx.run_until_parked();

    let (after, goes) = line_and_what_goes(&window, cx);
    assert_ne!(after, before);
    assert_eq!(goes, []);
}

#[gpui::test]
fn a_line_that_comes_into_sight_pushes_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work"), text_of_lines(2, 60)];
    let (window, link, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    reads(1, "src/one.rs", &link, cx);
    cx.simulate_keystrokes("shift-g");
    comes_to_rest(cx);
    reads(1, "src/two.rs", &link, cx);

    cx.simulate_keystrokes("g g");

    let (line, goes) = line_and_what_goes(&window, cx);
    assert_eq!(line, "reading src/two.rs");
    assert_eq!(goes, []);
}

#[gpui::test]
fn with_movement_off_the_line_and_the_band_change_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of_one_that_reads(&core, Moves::No, cx);

    reads(1, "src/two.rs", &link, cx);
    let after = ("reading src/two.rs".to_string(), vec![]);
    assert_eq!(line_and_what_goes(&window, cx), after);

    are_now(1, vec![question(1, "failed")], &link, cx);
    assert_eq!(first_band(&window, cx), palette().header_band_here);
    assert!(!frame_after(8, cx));
}

fn first_band(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Hsla {
    last_painted(window, cx).bands[0].color
}

#[gpui::test]
fn the_glow_fades_once_the_agent_has_ended(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![text_of_lines(1, 1), question(2, "at_work")];
    let (window, link, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    let band = |cx: &mut VisualTestContext| last_painted(&window, cx).bands[1].color;
    assert_eq!(band(cx), palette().at_work_band());

    are_now(1, vec![text_of_lines(1, 1), question(2, "done")], &link, cx);
    assert_eq!(band(cx), palette().at_work_band());

    frame_after(250, cx);
    let half_way = band(cx);
    let at_work = palette().at_work_band();
    let expected = palette().header_band.blend(at_work.opacity(0.5));
    assert_eq!(half_way, expected);

    assert!(frame_after(250, cx));
    assert_eq!(band(cx), palette().header_band);
    assert!(!frame_after(8, cx));
}

/// Of a block that was at work out of sight nobody saw the glow, so nothing fades.
#[gpui::test]
fn a_header_that_comes_into_sight_has_no_glow_that_fades(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let blocks = vec![question(1, "at_work"), text_of_lines(2, 60)];
    let (window, link, cx) = window_at_work(&core, blocks, Moves::Yes, cx);
    cx.simulate_keystrokes("shift-g");
    comes_to_rest(cx);
    are_now(
        1,
        vec![question(1, "done"), text_of_lines(2, 60)],
        &link,
        cx,
    );

    cx.simulate_keystrokes("g g");

    assert_eq!(first_band(&window, cx), palette().header_band_here);
}
