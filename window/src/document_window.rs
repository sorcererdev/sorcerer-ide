#![cfg(target_os = "macos")]
//! The window of one document: it holds the view, passes it what the window sees, and follows the
//! system's light or dark setting.

use gpui::{
    Context, FocusHandle, IntoElement, Keystroke, Pixels, Render, ScrollDelta, Subscription,
    Window, WindowAppearance,
};
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::view::View;

use crate::frame_element::{FrameElement, LINE_HEIGHT, Painted};
use crate::theme::Theme;

/// The window's title for the repository folder named `repository`: for `sorcerer-ide`, it is
/// `sorcerer-ide — Sorcerer IDE`.
pub fn title_of(repository: &str) -> String {
    format!("{repository} — Sorcerer IDE")
}

/// The root of the window: the view of the document, the rows it was last told it has, the part of
/// a row the wheel has turned, the focus its element holds, the last key pressed, the theme, and
/// what was painted last.
///
/// Over version A of `fixed_clock.rs` in a window 400 pixels high, the view is told it has 19 rows
/// of text, and the window paints the header, lines 1 to 18 and the status row.
pub struct DocumentWindow {
    view: View,
    rows_told: Option<usize>,
    wheel: Wheel,
    focus: FocusHandle,
    last_key: Option<KeyPress>,
    theme: Theme,
    painted: Option<Painted>,
    _follows_the_system: Subscription,
}

impl DocumentWindow {
    /// The window over `view`, a view already settled, titled for `repository` and in the theme of
    /// the system's setting, which it follows as it changes. It takes the focus, so that keys
    /// reach it from the start.
    pub fn new(
        view: View,
        repository: &str,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) -> DocumentWindow {
        window.set_window_title(&title_of(repository));
        let follows_the_system = cx.observe_window_appearance(window, |document, window, cx| {
            document.appearance_changed(window.appearance(), cx);
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        DocumentWindow {
            view,
            rows_told: None,
            wheel: Wheel::default(),
            focus,
            last_key: None,
            theme: Theme::of_appearance(window.appearance()),
            painted: None,
            _follows_the_system: follows_the_system,
        }
    }

    /// The system's setting is now `appearance`: the window paints again in its theme.
    pub fn appearance_changed(
        &mut self,
        appearance: WindowAppearance,
        cx: &mut Context<DocumentWindow>,
    ) {
        self.theme = Theme::of_appearance(appearance);
        cx.notify();
    }

    /// The number of rows of text the view was last told the window has: 0 before the first frame.
    pub fn rows_asked(&self) -> usize {
        self.rows_told.unwrap_or(0)
    }

    /// What the window painted in its last frame; `None` before the first.
    pub fn painted(&self) -> Option<&Painted> {
        self.painted.as_ref()
    }

    /// The last press given to the view; `None` before the first.
    pub fn last_key(&self) -> Option<&KeyPress> {
        self.last_key.as_ref()
    }

    /// The focus the window's element holds.
    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The frame for a window of `rows` rows of text, and the theme to paint it in. The view is
    /// told the number of rows only when it is not the one it was told last.
    pub(crate) fn frame_of_rows(&mut self, rows: usize) -> (Frame, Theme) {
        if self.rows_told != Some(rows) {
            self.view.take(Input::Resize { rows });
            self.rows_told = Some(rows);
        }
        (self.view.frame(), self.theme)
    }

    /// Keeps what the element painted, for [`DocumentWindow::painted`].
    pub(crate) fn has_painted(&mut self, painted: Painted) {
        self.painted = Some(painted);
    }

    /// A key was pressed, or is held down and repeats: the view takes it, and the window paints
    /// again.
    pub(crate) fn key_pressed(&mut self, keystroke: &Keystroke, cx: &mut Context<DocumentWindow>) {
        let press = press_of(keystroke);
        self.last_key = Some(press.clone());
        self.view.take(Input::Key(press));
        cx.notify();
    }

    /// The wheel turned by `delta`. The view moves by the whole rows turned, and the part of a row
    /// left over waits for the next turn.
    pub(crate) fn wheel_turned(&mut self, delta: ScrollDelta, cx: &mut Context<DocumentWindow>) {
        // The system reports a turn down the text as a negative `y`.
        let (wheel, rows) = self.wheel.turned(-delta.pixel_delta(LINE_HEIGHT).y);
        self.wheel = wheel;
        if rows != 0 {
            self.view.take(Input::Scroll { rows });
            cx.notify();
        }
    }
}

impl Render for DocumentWindow {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) -> impl IntoElement {
        FrameElement::new(cx.entity())
    }
}

/// The view's press for a key as GPUI reports it. The `g` key with Shift is named `g` and types
/// `G`.
fn press_of(keystroke: &Keystroke) -> KeyPress {
    let held = keystroke.modifiers;
    KeyPress {
        name: keystroke.key.clone(),
        modifiers: Modifiers {
            control: held.control,
            option: held.alt,
            shift: held.shift,
            command: held.platform,
        },
        typed: character_typed(keystroke),
    }
}

/// The character the press puts in a text, if any. GPUI gives `enter` and `tab` a line end and a
/// tab, and `ctrl-space` a space: none of those is typed.
fn character_typed(keystroke: &Keystroke) -> Option<char> {
    if keystroke.modifiers.control || keystroke.modifiers.platform {
        return None;
    }
    let first = keystroke.key_char.as_ref()?.chars().next()?;
    (!first.is_control()).then_some(first)
}

/// The part of a row the wheel has turned down the text and the view has not yet moved, in pixels.
/// It is negative for a turn up.
#[derive(Clone, Copy, Debug, Default)]
struct Wheel {
    left_over: Pixels,
}

impl Wheel {
    /// The wheel after a turn of `distance` down the text, and the whole rows that turn moves.
    /// With rows of 20 pixels, a turn of 50 moves 2 rows and leaves 10; a further 10 moves the
    /// third and leaves none.
    fn turned(self, distance: Pixels) -> (Wheel, i32) {
        let turned = self.left_over + distance;
        let rows = (turned / LINE_HEIGHT).trunc();
        let left_over = turned - LINE_HEIGHT * rows;
        (Wheel { left_over }, rows as i32)
    }
}
