//! A composition in the view: what it does to the keys, and how it ends.

use crate::actions::action::Action;
use crate::actions::run::can_run;
use crate::composition::Composition;
use crate::exchange::InLine;

use crate::view::View;

impl View {
    /// Whether a typed character goes into the text or the prompt now: only then may one be composed. It
    /// is what the mapping says: `true` while typing and in the prompt, `false` in the normal mode.
    pub fn takes_typed_text(&self) -> bool {
        self.keys.takes_characters()
    }

    /// The text of the line the system's input method is to compose in, and the byte in it where the
    /// composition goes.
    ///
    /// In the document it is the first head's line, without its line end, and the head's byte in it: with
    /// the head on the `t` of `étoile` that is `("étoile", 2)`. An empty line gives `("", 0)`. It is
    /// `None` where there is no cursor.
    ///
    /// While the prompt is open it is the prompt's line, whatever the head is, and its end: with `mo`
    /// typed, `("mo", 2)`. Text is typed only at the end of the prompt.
    pub fn line_at_the_head(&self) -> Option<(String, usize)> {
        if let Some(prompt) = self.prompt() {
            return Some((prompt.line().to_string(), prompt.line().len()));
        }
        let head = self.first_head()?;
        let line = self.text().line_at(head)?;
        let byte = head.byte.checked_sub(line.start())?;
        Some((line.text().to_string(), byte.min(line.text().len())))
    }

    /// A composition is open, or has changed: `text` is all of it. Empty text gives it up. The first of a
    /// composition takes in what a begun sequence of keys typed, as a click does, so that it comes before
    /// what is composed.
    pub(super) fn take_the_composing(&mut self, text: String) {
        if text.is_empty() || !self.is_ready_to_compose() {
            return self.give_up_the_composition();
        }
        if self.composition.is_none() {
            self.take_in_what_the_keys_so_far_typed();
        }
        self.composition = Some(Composition { text });
    }

    /// The composition has ended with `text`: it is one `insert_text`, taken in turn as a key is.
    pub(super) fn take_the_composed(&mut self, text: String) {
        self.give_up_the_composition();
        if !text.is_empty() && self.takes_typed_text() {
            self.take_in_turn(InLine::Action(Action::InsertText(Some(text))));
        }
    }

    pub(super) fn give_up_the_composition(&mut self) {
        self.composition = None;
    }

    /// Whether text could be typed now, and so composed: the document has come, and the prompt is open or
    /// the head is in text that is shown.
    fn is_ready_to_compose(&self) -> bool {
        let insert = Action::InsertText(Some(String::new()));
        self.has_opened() && self.takes_typed_text() && can_run(&insert, self)
    }

    fn take_in_what_the_keys_so_far_typed(&mut self) {
        if let Some(insert) = self.insert_of_the_keys_so_far() {
            self.drop_the_keys_so_far();
            self.run_a_row_of(vec![insert]);
        }
    }
}
