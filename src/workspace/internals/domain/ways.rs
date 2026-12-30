//! The ways bytes went: where some bytes of an older text of a file are in every text since.

use std::ops::Range;
use std::sync::Arc;

use super::changes::KeptChange;
use super::whereabouts::Whereabouts;

/// Where some bytes of one text of a file are in that text, and after each change since.
///
/// It goes from the older text on, where [`WhereNow`](super::where_now::WhereNow) goes back from the
/// text now, and it follows the bytes in the same two ways. With the `ab` of the example there:
///
/// | After                      | `a` is at | `b` is at |
/// |----------------------------|-----------|-----------|
/// | `ab` is typed              | 1,037     | 1,038     |
/// | the backspace              | 1,037     | gone      |
/// | the agent's rename         | 1,049     | gone      |
/// | the backspace is taken back| 1,049     | 1,050     |
///
/// A byte is at one place in a text or at none, as an edit is taken back only once.
pub struct Ways {
    bytes: Range<usize>,
    /// The first is in the text the bytes were measured in, the next after the first change since,
    /// and so on.
    after_each: Vec<Whereabouts>,
}

impl Ways {
    /// The ways of `bytes` from the text before the first change of `since` on. `since` is every
    /// change from that text to the text now, oldest first.
    pub fn of(bytes: Range<usize>, since: &[Arc<KeptChange>]) -> Ways {
        let mut after_each = vec![Whereabouts::of_themselves(bytes.clone())];
        for made in 1..=since.len() {
            after_each.push(after_the_last(&since[..made], &after_each));
        }
        Ways { bytes, after_each }
    }

    /// For each text, oldest first, the range the bytes are in, or `None` (see
    /// `Whereabouts::in_one_piece`). In the example it is `1037..1039`, `None`, `None` and
    /// `1049..1051`.
    pub fn in_one_piece(&self) -> impl Iterator<Item = Option<Range<usize>>> + '_ {
        self.after_each
            .iter()
            .map(|whereabouts| whereabouts.in_one_piece(&self.bytes))
    }
}

/// Where the bytes are after the last change of `since`. `before_each` says where they are before
/// each change of `since`, in the same order.
fn after_the_last(since: &[Arc<KeptChange>], before_each: &[Whereabouts]) -> Whereabouts {
    let last = &since[since.len() - 1];
    let stayed = before_each[since.len() - 1].then(&Whereabouts::of_those_that_stayed(last));
    match place_of_what_it_takes_back(last, since) {
        Some(taken_back) => {
            let brought_back = Whereabouts::of_those_brought_back_by(last);
            stayed.with(before_each[taken_back].then(&brought_back))
        }
        None => stayed,
    }
}

/// The index in `since` of the edit that `change` takes back, or `None` when it takes none back or
/// one from before.
fn place_of_what_it_takes_back(change: &KeptChange, since: &[Arc<KeptChange>]) -> Option<usize> {
    let number = change.made.takes_back?;
    since
        .binary_search_by_key(&number, |change| change.made.number)
        .ok()
}
