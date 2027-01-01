//! The stars beside the text: the one of the status row and that of a header turn together, and nothing is painted while
//! none is in sight.
#![cfg(target_os = "macos")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, Hsla, TestAppContext, VisualTestContext};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{Message, Push};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::painted_rows::PaintedRun;
use support::{
    A_PATH, TestCore, TestLink, frames_until_it_rests, last_painted, moving_window_of_20_rows,
    text_of_the_last_row, window_of_20_rows,
};

/// A window on version A with the movement on, which a person has just come to, and the link of its code.
fn window_in_front<'a>(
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
    leave(cx);
    come_back(cx);
    frames_until_it_rests(cx);
    (window, link, cx)
}

fn leave(cx: &mut VisualTestContext) {
    cx.deactivate_window();
    cx.run_until_parked();
}

fn come_back(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}

/// The core tells the window that so many agents are at work.
fn are_at_work(working: usize, link: &TestLink, cx: &mut VisualTestContext) {
    let tasks = Push::Tasks {
        working,
        tasks: Vec::new(),
    };
    link.tell(FromTheLink::Message(Box::new(Message::Push(tasks))));
    cx.run_until_parked();
}

/// The color of the star in the status row as it is painted now, if one is there.
fn star_of_the_status(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<Hsla> {
    let painted = last_painted(window, cx);
    let is_the_star = |run: &&PaintedRun| run.text == "✦";
    let star = painted.rows.last()?.iter().find(is_the_star);
    star.map(|star| star.color)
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

/// 10 seconds pass, and nothing is painted.
fn assert_nothing_is_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) {
    let before = last_painted(window, cx);
    let paints = paints_asked(window, cx);
    for _ in 0..100 {
        wait(100, cx);
    }
    assert_eq!(paints.get(), 0);
    assert_eq!(last_painted(window, cx), before);
}

#[gpui::test]
fn the_star_of_the_status_row_turns_every_700_ms(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_in_front(&core, cx);
    assert_nothing_is_painted(&window, cx);

    are_at_work(1, &link, cx);
    let text = text_of_the_last_row(&last_painted(&window, cx));
    assert!(text.ends_with("  ✦ 1 at work"), "{text}");
    let first = star_of_the_status(&window, cx).expect("the star is there");

    wait(699, cx);
    assert_eq!(star_of_the_status(&window, cx), Some(first));
    wait(1, cx);
    let second = star_of_the_status(&window, cx).expect("the star is there");
    assert_ne!(second, first);
    wait(700, cx);
    assert_eq!(star_of_the_status(&window, cx), Some(first));
    assert_eq!(text_of_the_last_row(&last_painted(&window, cx)), text);
}

#[gpui::test]
fn nothing_is_painted_once_the_agent_has_ended(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_in_front(&core, cx);
    are_at_work(1, &link, cx);
    wait(700, cx);

    are_at_work(0, &link, cx);

    assert_eq!(star_of_the_status(&window, cx), None);
    assert_nothing_is_painted(&window, cx);
}

#[gpui::test]
fn the_star_is_still_while_the_window_is_not_in_front(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, link, cx) = window_in_front(&core, cx);
    are_at_work(1, &link, cx);

    leave(cx);
    assert!(star_of_the_status(&window, cx).is_some());
    assert_nothing_is_painted(&window, cx);

    let before = star_of_the_status(&window, cx);
    come_back(cx);
    wait(700, cx);
    assert_ne!(star_of_the_status(&window, cx), before);
}

#[gpui::test]
fn the_star_is_there_and_still_with_movement_off(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    leave(cx);
    come_back(cx);

    are_at_work(1, &link, cx);

    assert!(star_of_the_status(&window, cx).is_some());
    assert_nothing_is_painted(&window, cx);
}

/// The star is in the pane that has no keys, and it turns all the same.
#[gpui::test]
fn the_star_of_the_other_pane_turns_too(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let notes = core.notes();
    let (window, link, cx) = window_in_front(&core, cx);
    window.update_in(cx, |document, window, cx| {
        document.take_in_the_notes(notes.view, notes.link, notes.messages, window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("space v ctrl-l");
    frames_until_it_rests(cx);
    are_at_work(1, &link, cx);
    let star_of_the_code = |cx: &mut VisualTestContext| {
        window.read_with(cx, |window, _| {
            let painted = window.painted_in(Buffer::Code).expect("the code is there");
            let runs = painted.rows.iter().flatten();
            let mut stars = runs.filter(|run| run.text == "✦").map(|run| run.color);
            stars.next().expect("the star is there")
        })
    };
    let has_the_keys = window.read_with(cx, |window, _| {
        window.painted_in(Buffer::Code).unwrap().frame.has_the_keys
    });
    assert!(!has_the_keys);

    let before = star_of_the_code(cx);
    wait(700, cx);
    assert_ne!(star_of_the_code(cx), before);
}
