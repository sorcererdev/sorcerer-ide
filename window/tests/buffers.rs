//! The two buffers in one window: what is painted as one takes the place of the other, and which link is asked.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use sorcerer_ide_window::document_window::DocumentWindow;
use support::{
    A_PATH, Settled, TestCore, TestLink, frames_until_it_rests, last_painted,
    moving_window_of_20_rows, row_painted,
};

/// The window over `core`, its movement on, with the notes behind the code.
fn window_with_notes(
    core: &TestCore,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, Arc<TestLink>, VisualTestContext) {
    let Settled {
        view,
        link,
        messages,
    } = core.notes();
    let (window, cx) = moving_window_of_20_rows(core.settled_view(A_PATH), cx);
    let asked_on = Arc::clone(&link);
    window.update_in(cx, |document, window, cx| {
        document.take_in_the_notes(view, link, messages, window, cx);
    });
    cx.run_until_parked();
    (window, asked_on, cx.clone())
}

/// The code was far down, and the notes begin at their top: nothing slides from the one to the other.
#[gpui::test]
fn the_swap_is_painted_in_place(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, _, mut cx) = window_with_notes(&core, cx);
    let cx = &mut cx;
    cx.simulate_keystrokes("shift-g");
    frames_until_it_rests(cx);
    let code = last_painted(&window, cx);
    cx.simulate_keystrokes("space p i x escape");
    frames_until_it_rests(cx);

    cx.simulate_keystrokes("space p");

    assert_eq!(frames_until_it_rests(cx), 0, "nothing moves");
    assert_eq!(last_painted(&window, cx), code);

    cx.simulate_keystrokes("space p");

    assert_eq!(frames_until_it_rests(cx), 0, "nothing moves");
    assert_eq!(row_painted(1, &window, cx), "x");
}

#[gpui::test]
fn what_is_typed_in_the_notes_goes_on_their_own_link(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, notes, mut cx) = window_with_notes(&core, cx);
    let cx = &mut cx;

    cx.simulate_keystrokes("space p i a b");

    assert_eq!(row_painted(1, &window, cx), "ab");
    assert_eq!(notes.texts_typed(), ["a", "b"]);
}
