//! A composition in the view: what it does to the keys, and how it ends. And what a begun sequence of keys
//! has typed, which is shown as a composition is.

use crate::actions::action::Action;
use crate::composition::Composition;
use crate::exchange::InLine;
use crate::key_target::KeyTarget;

use crate::view::View;

impl View {
    /// Whether a typed character goes into the text or the prompt now: only then may one be composed. It
    /// is what the mapping says in the context now: `true` while typing and in the prompt, `false` in the
    /// normal mode. A row that waits may change it when its reply comes.
    pub fn takes_typed_text(&self) -> bool {
        self.keys.accepts_text()
    }

    /// Whether the window may let the system's input method compose text now: where typed text is taken, and
    /// also while something waits. With an `o` on its way to the core the mode is not yet the one it
    /// sets, and an accent begun then belongs in the new line. The view holds the composition, and gives it
    /// up if it turns out that nothing is typed there.
    pub fn takes_composed_text(&self) -> bool {
        self.takes_typed_text() || self.is_waiting()
    }

    /// The composition that is open, which is that of the frame.
    pub fn composition(&self) -> Option<&Composition> {
        self.composition.as_ref()
    }

    /// What a begun sequence of keys has typed and would go in as text if it came to nothing, for the
    /// frame to show at the cursor: `j` with `j k` bound where a person types. It is not sent and is in no
    /// text yet. `None` where typed text goes nowhere, as for the `g` of `g g`, and while a composition is
    /// open, which is shown alone. A key that waits in line has begun no sequence yet.
    pub(super) fn typed_so_far(&self) -> Option<String> {
        if self.composition.is_some() {
            return None;
        }
        match self.insert_of_the_pending_keys()? {
            Action::InsertText(text) => text,
            _ => None,
        }
    }

    /// The text of the line the system's input method is to compose in, and the byte in it where the
    /// composition goes. It is the line as it is drawn, without the indentation its block hides.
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
        let byte = head.byte.checked_sub(line.edge())?;
        let drawn = line.drawn_text();
        Some((drawn.to_string(), byte.min(drawn.len())))
    }

    /// A composition is open, or has changed: `text` is all of it. Empty text, or no place to type it, gives
    /// it up. It may be open while a row waits for the core. The first of a composition takes in what a
    /// begun sequence of keys typed, as a click does, so that it comes before what is composed.
    pub(super) fn take_the_composing(&mut self, text: String) {
        if text.is_empty() || (!self.is_waiting() && !self.typed_text_goes_somewhere()) {
            return self.give_up_the_composition();
        }
        if self.composition.is_none() {
            self.take_in_what_the_pending_keys_typed();
        }
        self.composition = Some(Composition { text });
    }

    /// The composition has ended with `text`. It is typed in its turn, as a key is, and not before.
    pub(super) fn take_the_composed(&mut self, text: String) {
        self.give_up_the_composition();
        if !text.is_empty() {
            self.take_in_turn(InLine::Composed(text));
        }
    }

    /// The text of an ended composition has its turn: it is one `insert_text` where typed text goes now,
    /// and nothing where it goes nowhere.
    pub(super) fn type_what_was_composed(&mut self, text: String) {
        if self.takes_typed_text() {
            let text = self.as_it_can_be_typed(text);
            self.run_now(Action::InsertText(Some(text)));
        }
    }

    /// Gives up a composition that outlived its place: typed text goes nowhere now (a row changed the
    /// mode), or the head is gone, so that nothing could be typed. Keys are dropped while one is open, so
    /// it never stays for ever.
    pub(super) fn give_up_a_composition_with_no_place(&mut self) {
        if self.composition.is_some() && !self.is_waiting() && !self.typed_text_goes_somewhere() {
            self.give_up_the_composition();
        }
    }

    pub(super) fn give_up_the_composition(&mut self) {
        self.composition = None;
    }

    /// Whether text typed now would go somewhere: into the prompt, which needs no core, or into the text
    /// of a document that has come, at a head that is there.
    fn typed_text_goes_somewhere(&self) -> bool {
        let has_a_place = if self.prompt().is_some() {
            !self.is_opening()
        } else {
            self.has_opened() && self.first_head().is_some()
        };
        has_a_place && self.takes_typed_text()
    }

    /// `text` with no line end in it where it goes into the prompt, which holds one line: `m\no` is `mo`.
    /// Elsewhere it goes on as it was given: each line it goes into has it with its own line end.
    fn as_it_can_be_typed(&self, text: String) -> String {
        if self.prompt().is_some() {
            text.replace(['\r', '\n'], "")
        } else {
            text
        }
    }

    fn take_in_what_the_pending_keys_typed(&mut self) {
        if self.exchange.has_a_line() {
            return self.exchange.put_in_line(InLine::CompositionBegun);
        }
        self.type_what_the_pending_keys_typed();
    }

    /// Types what a begun sequence of keys typed, and ends that sequence.
    pub(super) fn type_what_the_pending_keys_typed(&mut self) {
        let keys = self.keys.pending_keys();
        let were_for_what_is_gone = keys.is_some_and(|keys| keys.key_target() == KeyTarget::Gone);
        if let Some(insert) = self.insert_of_the_pending_keys() {
            self.drop_the_pending_keys();
            self.run_a_row_of(vec![insert]);
        } else if were_for_what_is_gone {
            self.drop_the_pending_keys();
        }
    }

    /// Whether where typed text goes is not yet known: a row waits for the core, something is in line, or
    /// the document is on its way. A composition is held then, and judged once nothing waits.
    pub(super) fn is_waiting(&self) -> bool {
        self.exchange.has_a_line() || self.is_opening()
    }
}
