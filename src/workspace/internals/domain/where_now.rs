//! Where the bytes of an older text of a file are in the text now, while one looks back from change
//! to change.

use std::collections::BTreeMap;
use std::ops::Range;

use super::author::Author;
use super::changes::{ChangeNumber, KeptChange};
use super::whereabouts::Whereabouts;

/// Where the bytes of one older text of a file are in the text now.
///
/// The older text is the text now itself at first. `before` goes one change further back, and
/// `after` follows the text now when it changes. So a long row of edits is taken back in one walk:
/// each edit is one step, and not a walk of its own through all the changes since.
///
/// A byte goes on in one of two ways: it stayed in place through a change, or it was taken out, and
/// a later change took that edit back and so brought the very same byte. A person types `ab` in
/// version A at byte 1,037 and presses backspace; then an agent renames `at`, which stands above
/// and grows by 12 bytes, and the backspace is taken back. Looking back from there, the `ab` is
/// found so:
///
/// | The older text is the one before | `a` is at | `b` is at        |
/// |----------------------------------|-----------|------------------|
/// | the backspace was taken back     | 1,049     | (it has no `b`)  |
/// | the agent's rename               | 1,049     | (it has no `b`)  |
/// | the backspace                    | 1,049     | 1,050            |
///
/// Where the `b` is comes from the first step, which goes back past the change that brought it. It
/// waits in `taken_back` until the backspace, which took the `b` out, is reached.
pub struct WhereNow {
    bytes: Whereabouts,
    /// The edits up to the older text that a change since has taken back, by their numbers.
    taken_back: BTreeMap<ChangeNumber, TakenBack>,
}

/// An edit that was taken back.
struct TakenBack {
    by: Author,
    /// Where the bytes it had taken out are now. The older text of these is the one before it.
    brought_back: Whereabouts,
}

impl WhereNow {
    /// The text now, which is `length` bytes long, in itself.
    pub fn of_the_text_now(length: usize) -> WhereNow {
        WhereNow {
            bytes: Whereabouts::of_themselves(0..length),
            taken_back: BTreeMap::new(),
        }
    }

    /// The range that `bytes` of the older text are in now, or `None` (see
    /// `Whereabouts::in_one_piece`).
    pub fn in_one_piece(&self, bytes: &Range<usize>) -> Option<Range<usize>> {
        self.bytes.in_one_piece(bytes)
    }

    /// Who took back the edit `number`, one of those up to the older text, or `None` when it stands.
    pub fn taken_back_by(&self, number: ChangeNumber) -> Option<Author> {
        self.taken_back.get(&number).map(|taken_back| taken_back.by)
    }

    /// The same for the text before `change`, which is the change that gave the older text.
    pub fn before(mut self, change: &KeptChange) -> WhereNow {
        let brought_back = Whereabouts::of_those_brought_back_by(change).then(&self.bytes);
        self.note_what_it_takes_back(change, brought_back);
        let stayed = Whereabouts::of_those_that_stayed(change).then(&self.bytes);
        self.bytes = match self.taken_back.remove(&change.made.number) {
            Some(taken_back) => stayed.with(taken_back.brought_back),
            None => stayed,
        };
        self
    }

    /// The same for the text now that `latest` gives. The older text stays what it was.
    pub fn after(mut self, latest: &KeptChange) -> WhereNow {
        let stayed = Whereabouts::of_those_that_stayed(latest);
        self.bytes = self.bytes.then(&stayed);
        for taken_back in self.taken_back.values_mut() {
            taken_back.brought_back = taken_back.brought_back.then(&stayed);
        }
        self.note_what_it_takes_back(latest, Whereabouts::of_those_brought_back_by(latest));
        self
    }

    fn note_what_it_takes_back(&mut self, change: &KeptChange, brought_back: Whereabouts) {
        if let Some(number) = change.made.takes_back {
            let by = change.made.author;
            self.taken_back
                .insert(number, TakenBack { by, brought_back });
        }
    }
}
