//! `paste`: from the register at once, or from the clipboard once the window has said what that holds.

use crate::actions::action::Place;
use crate::actions::operators::copied;
use crate::actions::pasting::Pasting;
use crate::actions::row::Ran;
use crate::effect::Effect;
use crate::register::{Register, RegisterName};
use crate::selections::selection::Covered;
use crate::view::View;

/// Shown when the clipboard is empty, or holds a picture.
const NO_TEXT: &str = "the clipboard holds no text";

/// Shown when a count, or the text itself, makes a paste longer than the core can be sent.
const TOO_LONG: &str = "the text to paste is too long";

/// Shown when others took out all that was selected while the window read the clipboard. A cursor covers
/// the character it is on, and that one was never chosen.
const NOTHING_TO_PASTE_OVER: &str = "the text to paste over is gone";

/// Where the text of a paste is.
enum PasteFrom {
    /// Here.
    Register(Register),
    /// On the clipboard, which only the window can read.
    TheWindow,
    /// Nowhere: the window has read the clipboard, and it holds no text.
    Nothing,
}

impl View {
    /// Whether there is a text to paste, or a clipboard to ask for it.
    pub(crate) fn has_something_to_paste(&self) -> bool {
        self.exchange.has_the_clipboard()
            || self.is_to_paste_from_the_clipboard()
            || self
                .register
                .as_ref()
                .is_some_and(|register| !register.text.is_empty())
    }

    fn is_to_paste_from_the_clipboard(&self) -> bool {
        self.waiting().register() == Some(RegisterName::Clipboard)
    }

    /// Pastes at every selection, as often as the count that waits says. For the clipboard's text the row
    /// first waits for the window, and this then runs again. The count waits that long.
    pub(crate) fn paste(&mut self, place: Place) -> Ran {
        if self.exchange.has_lost_what_to_paste_over() {
            return self.give_the_paste_up(NOTHING_TO_PASTE_OVER);
        }
        if self.lets_go_of_edits() {
            return self.let_go_of_an_edit();
        }
        match self.what_to_paste_from() {
            PasteFrom::Register(register) => self.paste_from(&register, place),
            PasteFrom::TheWindow => {
                self.exchange.await_the_clipboard(self.what_to_paste_over());
                self.ask_the_window(Effect::ReadClipboard);
                Ran::PausesAndRunsAgain
            }
            PasteFrom::Nothing => self.give_the_paste_up(NO_TEXT),
        }
    }

    fn what_to_paste_from(&mut self) -> PasteFrom {
        let last = self.register.as_ref();
        match self.exchange.use_the_clipboard() {
            Some(Some(text)) if !text.is_empty() => {
                PasteFrom::Register(Register::of_clipboard(text, last))
            }
            Some(_) => PasteFrom::Nothing,
            None if self.is_to_paste_from_the_clipboard() => PasteFrom::TheWindow,
            None => last.map_or(PasteFrom::Nothing, |last| PasteFrom::Register(last.clone())),
        }
    }

    /// Has the text of `register` put in. What was selected goes in the register once the core has
    /// made the edit: a paste that is refused can so be made again. It never goes on the clipboard, as
    /// `+` says where the text comes from.
    fn paste_from(&mut self, register: &Register, place: Place) -> Ran {
        let count = self.waiting().count().unwrap_or(1);
        let pasting = Pasting::in_view(self, register, count, place);
        let covered = pasting.covered();
        let Some(planned) = pasting.planned() else {
            return self.give_the_paste_up(TOO_LONG);
        };
        let copied = copied(&covered, &self.text());
        self.have_made(planned.copying(copied))
    }

    /// What is selected, for the text of the clipboard to take the place of: nothing for a cursor.
    fn what_to_paste_over(&self) -> Vec<Covered> {
        let covers = self.settings_in_force().selection;
        let covered = self.selections.covered(covers, &self.text());
        covered.into_iter().filter(|one| !one.is_empty()).collect()
    }

    fn give_the_paste_up(&mut self, why: &str) -> Ran {
        self.drop_what_waits();
        self.give_notice(why.to_string());
        Ran::GivesUp
    }

    /// The window has read the clipboard. The paste that waits for it goes on, once a document that is to
    /// be read again has come too. When nothing waits for it, nothing is done.
    pub(super) fn take_the_clipboard(&mut self, text: Option<String>) {
        self.exchange.clipboard_has_come(text);
        if let Some(row) = self.exchange.row_to_go_on_with() {
            self.run_the_row(row);
        }
    }
}
