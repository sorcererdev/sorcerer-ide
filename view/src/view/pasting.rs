//! The clipboard: every copy goes on it, and `paste` and `insert_clipboard` take their text from it once the
//! window has said what it holds.

use crate::actions::action::{Action, Place};
use crate::actions::operators::copied;
use crate::actions::pasting::Pasting;
use crate::actions::row::Ran;
use crate::effect::Effect;
use crate::register::Register;
use crate::selections::selection::Covered;
use crate::view::View;

/// Shown when the clipboard is empty, or holds a picture.
const NO_TEXT: &str = "the clipboard holds no text";

/// Shown when a count, or the text itself, makes a paste longer than the core can be sent.
const TOO_LONG: &str = "the text to paste is too long";

/// Shown when others took out all that was selected while the window read the clipboard. A cursor covers
/// the character it is on, and that one was never chosen.
const NOTHING_TO_PASTE_OVER: &str = "the text to paste over is gone";

impl View {
    /// Puts `copied` on the clipboard, and keeps it: the clipboard does not say whether it is lines.
    pub(super) fn put_on_the_clipboard(&mut self, copied: Register) {
        self.ask_the_window(Effect::ToClipboard(copied.text.clone()));
        self.register = Some(copied);
    }

    /// Pastes the clipboard's text at every selection, as often as the count that waits says. The count waits
    /// for the window too.
    pub(crate) fn paste(&mut self, place: Place) -> Ran {
        if self.lets_go_of_edits() && !self.exchange.has_lost_what_to_paste_over() {
            return self.let_go_of_an_edit();
        }
        match self.text_of_the_clipboard() {
            Ok(text) => {
                let register = Register::of_clipboard(text, self.register.as_ref());
                self.paste_from(&register, place)
            }
            Err(ran) => ran,
        }
    }

    /// Has the row go on with an `insert_text` of the clipboard's text, which is then typed text like any
    /// other. The prompt holds one line, and gets the first of the text without its line end.
    pub(crate) fn insert_the_clipboard(&mut self) -> Ran {
        match self.text_of_the_clipboard() {
            Ok(text) if self.prompt().is_some() => insert_of(first_line_of(&text)),
            Ok(text) => insert_of(&text),
            Err(ran) => ran,
        }
    }

    /// The clipboard's text, which is not empty, or what the row does without it: first it waits for the window,
    /// and then the action that asked runs again. With no text, or with nothing left of what was
    /// selected, the row ends.
    fn text_of_the_clipboard(&mut self) -> Result<String, Ran> {
        if self.exchange.has_lost_what_to_paste_over() {
            return Err(self.give_the_paste_up(NOTHING_TO_PASTE_OVER));
        }
        match self.exchange.use_the_clipboard() {
            Some(Some(text)) if !text.is_empty() => Ok(text),
            Some(_) => Err(self.give_the_paste_up(NO_TEXT)),
            None => {
                self.exchange.await_the_clipboard(self.what_to_paste_over());
                self.ask_the_window(Effect::ReadClipboard);
                Err(Ran::PausesAndRunsAgain)
            }
        }
    }

    /// Has the text of `register` put in. `paste after` puts what was selected on the clipboard once the core has
    /// made the edit: a paste that is refused can so be made again. `paste before` leaves the clipboard alone, so
    /// that one text can take the place of several.
    fn paste_from(&mut self, register: &Register, place: Place) -> Ran {
        let count = self.waiting().count().unwrap_or(1);
        let pasting = Pasting::in_view(self, register, count, place);
        let covered = pasting.covered();
        let Some(planned) = pasting.planned() else {
            return self.give_up_a_text_too_long();
        };
        let copied = match place {
            Place::After => copied(&covered, &self.text()),
            Place::Before => None,
        };
        self.have_made(planned.copying(copied))
    }

    /// What is selected, for the text of the clipboard to take the place of: nothing for a cursor, and nothing
    /// while the text goes into the prompt.
    fn what_to_paste_over(&self) -> Vec<Covered> {
        if self.prompt().is_some() {
            return Vec::new();
        }
        let covered = self.covered().into_iter();
        covered.filter(|one| !one.is_empty()).collect()
    }

    /// Makes no edit, as the core could not be sent it, and says so.
    pub(crate) fn give_up_a_text_too_long(&mut self) -> Ran {
        self.give_the_paste_up(TOO_LONG)
    }

    fn give_the_paste_up(&mut self, why: &str) -> Ran {
        self.drop_what_waits();
        self.give_notice(why.to_string());
        Ran::GivesUp
    }

    /// The window has read the clipboard. The row that waits for it goes on, once a document that is to
    /// be read again has come too. When nothing waits for it, nothing is done.
    pub(super) fn take_the_clipboard(&mut self, text: Option<String>) {
        self.exchange.clipboard_has_come(text);
        if let Some(row) = self.exchange.row_to_go_on_with() {
            self.run_the_row(row);
        }
    }
}

fn insert_of(text: &str) -> Ran {
    Ran::GoesOnWith(Action::InsertText(Some(text.to_string())))
}

/// `a` of `a\r\nb`, and nothing of `\nb`.
fn first_line_of(text: &str) -> &str {
    text.split(['\r', '\n']).next().unwrap_or_default()
}
