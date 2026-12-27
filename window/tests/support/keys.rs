//! Keys as the system reports them.

use gpui::{InputEvent, KeyDownEvent, Keystroke, VisualTestContext};

/// A person's own mapping, with a sequence of two letters bound where they type.
pub const J_K: &str = r#"
name = "mine"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

/// Presses a key as the system reports it, written as GPUI's tests write one: `shift-g->G` is the
/// `g` key with Shift, typing `G`. Nothing is filled in for a key written without what it types.
pub fn press_as_reported(cx: &mut VisualTestContext, keystroke: &'static str) {
    cx.simulate_event(key_down(keystroke));
}

/// The event of that press, as the key goes down.
pub fn key_down(keystroke: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse(keystroke).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

/// The event of that key as it repeats, held down.
pub fn held_down(keystroke: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        is_held: true,
        ..key_down(keystroke)
    }
}

/// Whether the system gets the key after the window has seen it.
pub fn goes_on(cx: &mut VisualTestContext, event: KeyDownEvent) -> bool {
    let event = event.to_platform_input();
    let result = cx.update(|window, cx| window.dispatch_event(event, cx));
    cx.run_until_parked();
    result.propagate
}
