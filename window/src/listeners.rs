#![cfg(target_os = "macos")]
//! What the element listens to while a frame is shown: the wheel, the keys, the pointer and the
//! system's input method. Each event of the wheel, a key or the pointer goes to the window once, as it
//! bubbles up.

use std::time::Duration;

use gpui::{
    App, Bounds, DispatchPhase, ElementInputHandler, Entity, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Window,
};

use sorcerer_ide_view::buffers::Buffer;

use crate::document_window::{DocumentWindow, PressedOn};
use crate::frame_element::homes_of_the_text;
use crate::painted_rows::Places;
use crate::shaped_rows::{
    ShownText, beside_the_side, rows_that_fit, width_of_a_space, width_of_the_side,
};

/// Passes on each turn of the wheel over `pane`, which is at `bounds`.
pub(crate) fn listen_to_the_wheel(
    document: &Entity<DocumentWindow>,
    pane: Buffer,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let document = document.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && bounds.contains(&event.position) {
            let from_the_left = event.position.x - bounds.origin.x;
            document.update(cx, |document, cx| {
                document.wheel_turned(pane, event.delta, from_the_left, window, cx)
            });
        }
    });
}

/// Passes on each key pressed while the element holds the focus.
///
/// A key the view takes goes no further, or macOS would take it too: it would offer the accents of a letter that
/// is held down in place of repeating it, and beep at the others. A key pressed with Command does
/// go on, to the program's menu. There is no menu yet, so `cmd-q` and `cmd-w`, which are items of
/// one, do nothing.
///
/// A key that would only type goes on too, and the window does nothing with it: the system's input method
/// makes text of it, with caps lock and the dead keys of the layout, and gives that back.
pub(crate) fn listen_to_the_keys(document: &Entity<DocumentWindow>, window: &mut Window) {
    let document = document.clone();
    window.on_key_event(move |event: &KeyDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || document
                .read(cx)
                .is_for_the_system(event, window.capslock())
        {
            return;
        }
        document.update(cx, |document, cx| {
            document.key_pressed(&event.keystroke, window, cx)
        });
        if !event.keystroke.modifiers.platform {
            cx.stop_propagation();
        }
    });
}

/// Has the system's input method speak with the window while the element holds the focus. The element's
/// bounds are for the place of what it shows beside the text, such as a list of words to choose from.
pub(crate) fn listen_to_the_input_method(
    document: &Entity<DocumentWindow>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = document.read(cx).focus_handle().clone();
    let speaks_with = ElementInputHandler::new(bounds, document.clone());
    window.handle_input(&focus, speaks_with, cx);
}

/// Passes on where in the text of `pane` the left button goes down, where the pointer moves with it held,
/// and that it is let go.
pub(crate) fn listen_to_the_pointer(
    document: &Entity<DocumentWindow>,
    pane: Buffer,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    listen_to_the_button_going_down(document.clone(), pane, bounds, window);
    listen_to_the_pointer_moving(document.clone(), pane, bounds, window);
    listen_to_the_button_let_go(document.clone(), window);
}

fn listen_to_the_button_going_down(
    document: Entity<DocumentWindow>,
    pane: Buffer,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && bounds.contains(&event.position)
        {
            let text = text_now(&document, pane, bounds, window, cx);
            let on = what_is_at(event.position, &text);
            document.update(cx, |document, cx| {
                document.button_pressed(pane, event, on, window, cx)
            });
        }
    });
}

fn what_is_at(position: Point<Pixels>, text: &ShownText) -> PressedOn {
    if let Some(row) = text.row_beside_at(position) {
        return PressedOn::TheTree { row };
    }
    let pointer = text.pointer_at(position);
    pointer.map_or(PressedOn::NoRow, PressedOn::TheText)
}

fn listen_to_the_pointer_moving(
    document: Entity<DocumentWindow>,
    pane: Buffer,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.dragging()
            && let Some(pointer) =
                text_now(&document, pane, bounds, window, cx).pointer_nearest_to(event.position)
        {
            document.update(cx, |document, cx| {
                document.pointer_dragged(pane, event.position, pointer, window, cx)
            });
        }
    });
}

/// The rows of text that `pane` shows now, at `bounds`. They are not always those painted last: GPUI paints
/// before it passes on a key, but not before a mouse event, so the wheel can have turned since. Each row is where it is
/// drawn until the next paint, which is where the person sees it.
fn text_now(
    document: &Entity<DocumentWindow>,
    pane: Buffer,
    bounds: Bounds<Pixels>,
    window: &Window,
    cx: &App,
) -> ShownText {
    let document = document.read(cx);
    let (frame, palette) = document.frame_now(pane);
    let places = Places::of(&frame, rows_that_fit(bounds.size.height));
    let homes = homes_of_the_text(&frame, &places);
    let moving = document.motion(pane).moving_to(homes, Duration::ZERO, cx);
    let side = width_of_the_side(&frame, width_of_a_space(window));
    let bounds = beside_the_side(bounds, side);
    ShownText::of(
        &frame,
        &palette,
        &places,
        bounds,
        moving.text_away(),
        window,
    )
}

/// Any button counts: GPUI reports the left one as the right one while Control is held.
fn listen_to_the_button_let_go(document: Entity<DocumentWindow>, window: &mut Window) {
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            document.update(cx, |document, _| document.button_let_go());
        }
    });
}
