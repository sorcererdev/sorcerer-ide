//! The ways bytes went: where some bytes of an older text of a file are in every text since.

use std::ops::Range;
use std::sync::Arc;

use crate::kernel::kept::{Kept, Place, Run};

use super::changes::KeptChange;

/// Where some bytes of one text of a file are in that text, and after each change since.
///
/// A byte goes on in one of two ways: it stayed in place through a change, or it was taken out, and
/// a later change took that edit back and so brought the very same byte. The bytes that stayed do
/// not tell the second way by themselves, and it is a common one. A person types `ab` in version A
/// at byte 1,037 and presses backspace; then an agent renames `at`, which stands above and grows by
/// 12 bytes. Now both edits are taken back, the backspace first. Of the `ab`:
///
/// | After                      | `a` is at | `b` is at |
/// |----------------------------|-----------|-----------|
/// | `ab` is typed              | 1,037     | 1,038     |
/// | the backspace              | 1,037     | gone      |
/// | the agent's rename         | 1,049     | gone      |
/// | the backspace is taken back| 1,049     | 1,050     |
///
/// So the `ab` is in one piece again, at `1049..1051`, and can be taken back too.
///
/// A byte is at one place in a text or at none, as an edit is taken back only once. So there is one
/// landing for each text and not one for each way, however often edits are taken back and made
/// again.
pub struct Ways {
    bytes: Range<usize>,
    /// The first is in the text the bytes were measured in, the next after the first change since,
    /// and so on.
    landings: Vec<Landing>,
}

impl Ways {
    /// The ways of `bytes`, which are not empty, from the text before the first change of `since`
    /// on. `since` is every change from that text to the text now, oldest first.
    pub fn of(bytes: Range<usize>, since: &[Arc<KeptChange>]) -> Ways {
        let mut landings = vec![Landing::of_themselves(&bytes)];
        for made in 1..=since.len() {
            landings.push(landing_after(&since[..made], &landings));
        }
        Ways { bytes, landings }
    }

    /// For each text, oldest first, the range the bytes are in, when every one of them is there and
    /// they lie side by side in their old order; or `None`. In the example of [`Ways`] it is
    /// `1037..1039`, `None`, `None` and `1049..1051`.
    pub fn in_one_piece(&self) -> impl Iterator<Item = Option<Range<usize>>> + '_ {
        self.landings
            .iter()
            .map(|landing| landing.of_one_piece(&self.bytes))
    }
}

/// Where the bytes are after the last change of `since`. `landings` are those before each change
/// of `since`, in the same order.
fn landing_after(since: &[Arc<KeptChange>], landings: &[Landing]) -> Landing {
    let latest = &since[since.len() - 1];
    let stayed = landings[since.len() - 1].through(&latest.kept, Place::Stayed);
    let taken_back = since
        .iter()
        .position(|change| latest.takes_back() == Some(change.made.number));
    let brought = taken_back.map(|taken_back| landings[taken_back].brought_by(latest));
    Landing::joined(stayed.chain(brought.into_iter().flatten()).collect())
}

/// Where the bytes are in one text: runs of them in their old order, none touching the one before
/// it in both texts. Bytes in no run are gone.
struct Landing(Vec<Stretch>);

/// `len` of the bytes, which were at `old` in the text they were measured in, are at `now`.
#[derive(Clone, Copy)]
struct Stretch {
    old: usize,
    now: usize,
    len: usize,
}

impl Landing {
    fn of_themselves(bytes: &Range<usize>) -> Landing {
        Landing(vec![Stretch {
            old: bytes.start,
            now: bytes.start,
            len: bytes.len(),
        }])
    }

    /// The bytes that `kept` says went on to its new text in the way `place` names.
    fn through(&self, kept: &Kept, place: Place) -> impl Iterator<Item = Stretch> {
        self.0
            .iter()
            .flat_map(move |stretch| stretch.through(kept.runs(), place))
    }

    /// The bytes that `reversal` brought back, where this is the landing in the text it brings them
    /// from: the one before the edit that it takes back.
    ///
    /// The kernel tells of them in `brought_back`, or in `kept` when the text it was applied to had
    /// the very bytes of the one they come from.
    fn brought_by(&self, reversal: &KeptChange) -> Vec<Stretch> {
        reversal
            .brought_back
            .iter()
            .chain([&reversal.kept])
            .flat_map(|kept| self.through(kept, Place::Moved))
            .collect()
    }

    /// `stretches` in the old order of their bytes, those that go on from one another made one.
    fn joined(mut stretches: Vec<Stretch>) -> Landing {
        stretches.sort_by_key(|stretch| stretch.old);
        let joined = stretches
            .into_iter()
            .fold(Vec::new(), |mut joined: Vec<Stretch>, stretch| {
                match joined.last_mut() {
                    Some(last) if last.goes_on_in(&stretch) => last.len += stretch.len,
                    _ => joined.push(stretch),
                }
                joined
            });
        Landing(joined)
    }

    fn of_one_piece(&self, bytes: &Range<usize>) -> Option<Range<usize>> {
        match self.0[..] {
            [all] if all.len == bytes.len() => Some(all.now..all.now + all.len),
            _ => None,
        }
    }
}

impl Stretch {
    /// The parts of the stretch that lie in the runs of `place`, at the places those runs give.
    /// `runs` are sorted by where they start in the text before.
    fn through(self, runs: &[Run], place: Place) -> impl Iterator<Item = Stretch> {
        let end = self.now + self.len;
        let first = runs.partition_point(|run| run.old + run.len <= self.now);
        runs[first..]
            .iter()
            .take_while(move |run| run.old < end)
            .filter(move |run| run.place == place)
            .map(move |run| self.part_in(run))
    }

    /// The part of the stretch in `run`, which overlaps it.
    fn part_in(self, run: &Run) -> Stretch {
        let start = self.now.max(run.old);
        let end = (self.now + self.len).min(run.old + run.len);
        Stretch {
            old: self.old + (start - self.now),
            now: run.new + (start - run.old),
            len: end - start,
        }
    }

    fn goes_on_in(&self, next: &Stretch) -> bool {
        self.old + self.len == next.old && self.now + self.len == next.now
    }
}
