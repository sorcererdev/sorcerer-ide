//! A clipboard that answers a view as the window does.

use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::keys::press;

/// The system's clipboard of a test: what a view copies is on it, and a view that asks for it gets it.
#[derive(Debug, Default)]
pub struct Clipboard {
    /// `None` when it holds no text, as at the start.
    pub text: Option<String>,
    /// How often a view has read it.
    pub times_read: usize,
    /// What the view asked the window for besides, the oldest first.
    pub other_effects: Vec<Effect>,
}

impl Clipboard {
    /// One with `text` on it, which another program has put there.
    pub fn holding(text: &str) -> Clipboard {
        Clipboard {
            text: Some(text.to_string()),
            ..Clipboard::default()
        }
    }

    /// Does all that `view` asks the window for, until it asks no more. It gives back whether the view
    /// was told what the clipboard holds: it may then have something to ask of the core.
    pub fn serve(&mut self, view: &mut View) -> bool {
        let read_before = self.times_read;
        while let Some(effect) = view.next_effect() {
            match effect {
                Effect::ToClipboard(text) => self.text = Some(text),
                Effect::ReadClipboard => {
                    self.times_read += 1;
                    view.take(Input::Clipboard(self.text.clone()));
                }
                other => self.other_effects.push(other),
            }
        }
        self.times_read > read_before
    }

    /// Presses each of `keys` in turn in `view`, and serves it after each.
    pub fn press(&mut self, view: &mut View, keys: &str) {
        for spelling in keys.split(' ') {
            press(view, spelling);
            self.serve(view);
        }
    }
}
