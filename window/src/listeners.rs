#![cfg(target_os = "macos")]
//! What the element listens to while a frame is shown: the wheel, the keys and the pointer. Each
//! event goes to the window once, as it bubbles up.

use std::rc::Rc;

use gpui::{
    Bounds, DispatchPhase, Entity, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollEvent, Window,
};

use crate::document_window::DocumentWindow;
use crate::shaped_rows::ShownText;

/// Passes on each turn of the wheel over the element.
pub(crate) fn listen_to_the_wheel(
    document: &Entity<DocumentWindow>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let document = document.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && bounds.contains(&event.position) {
            document.update(cx, |document, cx| {
                document.wheel_turned(event.delta, window, cx)
            });
        }
    });
}

/// Passes on each key pressed while the element holds the focus.
///
/// The key goes no further, or macOS would take it too: it would offer the accents of a letter that
/// is held down in place of repeating it, and beep at the others. A key pressed with Command does
/// go on, so that `cmd-q` and the like still work.
pub(crate) fn listen_to_the_keys(document: &Entity<DocumentWindow>, window: &mut Window) {
    let document = document.clone();
    window.on_key_event(move |event: &KeyDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            document.update(cx, |document, cx| {
                document.key_pressed(&event.keystroke, window, cx)
            });
            if !event.keystroke.modifiers.platform {
                cx.stop_propagation();
            }
        }
    });
}

/// Passes on where on `text` the left button goes down, where the pointer moves with it held, and
/// that it is let go.
pub(crate) fn listen_to_the_pointer(
    document: &Entity<DocumentWindow>,
    text: &Rc<ShownText>,
    window: &mut Window,
) {
    listen_to_the_button_going_down(document.clone(), Rc::clone(text), window);
    listen_to_the_pointer_moving(document.clone(), Rc::clone(text), window);
    listen_to_the_button_let_go(document.clone(), window);
}

fn listen_to_the_button_going_down(
    document: Entity<DocumentWindow>,
    text: Rc<ShownText>,
    window: &mut Window,
) {
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
            let pointer = text.pointer_at(event.position);
            document.update(cx, |document, cx| {
                document.button_pressed(pointer, window, cx)
            });
        }
    });
}

fn listen_to_the_pointer_moving(
    document: Entity<DocumentWindow>,
    text: Rc<ShownText>,
    window: &mut Window,
) {
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.dragging()
            && let Some(pointer) = text.pointer_nearest_to(event.position)
        {
            document.update(cx, |document, cx| {
                document.pointer_dragged(pointer, window, cx)
            });
        }
    });
}

/// Any button counts: GPUI reports the left one as the right one while Control is held.
fn listen_to_the_button_let_go(document: Entity<DocumentWindow>, window: &mut Window) {
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            document.update(cx, |document, _| document.button_let_go());
        }
    });
}
