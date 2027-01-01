//! What the core is slow to answer: nothing is painted of that for 250 ms, and then a star in the margin of the status row,
//! until the answer is there.
#![cfg(target_os = "macos")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, Hsla, TestAppContext, VisualTestContext};
use sorcerer_ide_window::document_window::DocumentWindow;
use support::{
    A_PATH, Answers, TestCore, TestLink, frames_until_it_rests, last_painted,
    moving_window_of_20_rows, row_painted, text_of_the_last_row, window_of_20_rows,
};

/// A window on version A with the movement off, and the link of its code.
fn window_of<'a>(
    core: &TestCore,
    cx: &'a mut TestAppContext,
) -> (
    Entity<DocumentWindow>,
    Arc<TestLink>,
    &'a mut VisualTestContext,
) {
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    (window, link, cx)
}

/// The same with the movement on, and with the window the active one.
fn moving_window_in_front<'a>(
    core: &TestCore,
    cx: &'a mut TestAppContext,
) -> (
    Entity<DocumentWindow>,
    Arc<TestLink>,
    &'a mut VisualTestContext,
) {
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = moving_window_of_20_rows(settled, cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (window, link, cx)
}

fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}

/// The color of the star in the margin as it is painted now, if one is there.
fn star(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<Hsla> {
    let star = last_painted(window, cx).star_in_the_margin?;
    assert_eq!(star.text, "✦");
    Some(star.color)
}

fn bring_the_reply(link: &TestLink, cx: &mut VisualTestContext) {
    link.bring_the_reply();
    cx.run_until_parked();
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

#[gpui::test]
fn the_star_comes_after_250_ms_and_goes_with_the_answer(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    cx.simulate_keystrokes("i");
    link.answers(Answers::WhenBrought);

    cx.simulate_keystrokes("x");
    let before = last_painted(&window, cx);
    wait(249, cx);
    assert_eq!(star(&window, cx), None);
    assert_eq!(last_painted(&window, cx), before);
    wait(1, cx);
    assert!(star(&window, cx).is_some());

    // No text has moved for it.
    let after = last_painted(&window, cx);
    assert_eq!(after.rows, before.rows);
    assert_eq!(after.cursor, before.cursor);

    bring_the_reply(&link, cx);
    assert_eq!(star(&window, cx), None);
}

/// The first answer comes just in time, and the next request has its own 250 ms.
#[gpui::test]
fn each_request_has_its_own_time(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    cx.simulate_keystrokes("i");
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("x y");

    wait(249, cx);
    bring_the_reply(&link, cx);
    wait(249, cx);
    assert_eq!(star(&window, cx), None);
    wait(1, cx);
    assert!(star(&window, cx).is_some());
}

/// An answer that is there at once leaves no timer behind, and a star that is still is painted once.
#[gpui::test]
fn nothing_is_painted_for_a_wait_but_its_star(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    cx.simulate_keystrokes("i x");
    let paints = paints_asked(&window, cx);
    for _ in 0..100 {
        wait(100, cx);
    }
    assert_eq!(paints.get(), 0);

    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("y");
    let of_the_key = paints.get();
    for _ in 0..100 {
        wait(100, cx);
    }
    assert_eq!(paints.get(), of_the_key + 1);
}

#[gpui::test]
fn the_star_turns_with_the_others(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = moving_window_in_front(&core, cx);
    cx.simulate_keystrokes("i");
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("x");
    frames_until_it_rests(cx);
    wait(250, cx);
    let first = star(&window, cx).expect("the star is there");

    wait(700, cx);
    let second = star(&window, cx).expect("the star is there");

    assert_ne!(second, first);
}

/// The view has the star, but the window has no room for it: there is nothing to move then.
#[gpui::test]
fn a_star_with_no_room_moves_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = moving_window_in_front(&core, cx);
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("space a");
    cx.simulate_input(&"n".repeat(200));
    wait(250, cx);
    frames_until_it_rests(cx);
    assert!(last_painted(&window, cx).frame.star_in_the_margin);
    let paints = paints_asked(&window, cx);

    for _ in 0..30 {
        wait(100, cx);
    }

    assert_eq!(paints.get(), 0);
}

/// The line of the prompt is on the status row, and it stays where it is.
#[gpui::test]
fn the_star_stands_beside_an_open_prompt_too(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("space a n o");
    let before = last_painted(&window, cx);

    wait(250, cx);

    let after = last_painted(&window, cx);
    assert!(after.star_in_the_margin.is_some());
    assert_eq!(text_of_the_last_row(&after), text_of_the_last_row(&before));
    assert_eq!(after.cursor, before.cursor);
}

/// A line that is longer than the window begins left of its edge, and its letters are in the margin.
#[gpui::test]
fn no_star_stands_on_the_letters_of_a_long_line(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("space a");
    cx.simulate_input(&"n".repeat(200));

    wait(250, cx);

    let painted = last_painted(&window, cx);
    assert!(painted.frame.star_in_the_margin);
    assert_eq!(painted.star_in_the_margin, None);
}

#[gpui::test]
fn a_slow_history_has_the_star_behind_its_title(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("space h");
    assert_eq!(row_painted(0, &window, cx), "history");

    wait(249, cx);
    assert_eq!(row_painted(0, &window, cx), "history");
    wait(1, cx);

    assert_eq!(row_painted(0, &window, cx), "history  ✦");
    assert_eq!(star(&window, cx), None);
}

/// The look at the disk as a person comes back can be slow too, and nothing else is painted then.
#[gpui::test]
fn a_slow_look_at_the_disk_has_the_star(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_of(&core, cx);
    link.answers(Answers::WhenBrought);
    window.update_in(cx, |document, window, cx| {
        document.became_active(window, cx);
    });

    wait(249, cx);
    assert_eq!(star(&window, cx), None);
    wait(1, cx);

    assert!(star(&window, cx).is_some());
}
