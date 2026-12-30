//! Where the bytes of one text of a file are in a later one.

use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::kernel::kept::Place;

use super::changes::KeptChange;

/// Where the bytes of one text are in a later one, in stretches. Bytes in no stretch are gone.
///
/// The stretches are sorted by where they are in the older text. Two that go on from one another in
/// both texts are one, so bytes that lie side by side in both are always in one stretch.
///
/// With `(` put in at byte 1,037 of a text of 1,046 bytes, there are two: bytes 0 to 1,037 are
/// where they were, and bytes 1,037 to 1,046 are at 1,038 to 1,047.
#[derive(Clone, Debug)]
pub struct Whereabouts(Vec<Stretch>);

/// `len` bytes that start at `old` in the older text start at `now` in the later one.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    old: usize,
    now: usize,
    len: usize,
}

impl Whereabouts {
    /// `bytes` of a text in that same text: they are where they are.
    pub fn of_themselves(bytes: Range<usize>) -> Whereabouts {
        Whereabouts(vec![Stretch {
            old: bytes.start,
            now: bytes.start,
            len: bytes.len(),
        }])
    }

    /// The bytes of the text before `change` that stayed in place through it, in the text after.
    pub fn of_those_that_stayed(change: &KeptChange) -> Whereabouts {
        let runs = change.kept.runs().iter();
        let stayed = runs
            .filter(|run| run.place == Place::Stayed)
            .map(|run| Stretch {
                old: run.old,
                now: run.new,
                len: run.len,
            });
        Whereabouts::joined(stayed.collect())
    }

    /// The bytes that `reversal` brought back, in the text after it. The older text is the one
    /// before the edit that it took back, which had taken them out. A change that is no reversal
    /// brought nothing back.
    ///
    /// They are read from the reversal's own edits. The kernel's kept bytes cannot always tell: when
    /// the text a reversal is applied to happens to have the same bytes as the text they come from,
    /// the kernel takes them for a copy of what still stands there.
    ///
    /// The edits go from the end of the text to the start (see `TakingBack`), so what one brings
    /// back is moved on only by those after it in the list. After "bring `x` back at 9" and "delete
    /// `2..5`" the `x` is at 6.
    pub fn of_those_brought_back_by(reversal: &KeptChange) -> Whereabouts {
        let mut put_in_below = 0;
        let mut taken_out_below = 0;
        let mut brought_back = Vec::new();
        if reversal.made.takes_back.is_some() {
            for edit in reversal.made.edits.iter().rev() {
                if let Edit::Moved { at, bytes, .. } = edit {
                    brought_back.push(Stretch {
                        old: bytes.start,
                        now: at + put_in_below - taken_out_below,
                        len: bytes.len(),
                    });
                }
                put_in_below += edit.inserted().len();
                taken_out_below += edit.replaced().len();
            }
        }
        Whereabouts::joined(brought_back)
    }

    /// The same bytes one text further on: `next` leads there from the later text of this one.
    pub fn then(&self, next: &Whereabouts) -> Whereabouts {
        let further_on = self.0.iter().flat_map(|stretch| stretch.through(&next.0));
        Whereabouts::joined(further_on.collect())
    }

    /// The bytes of both, where `other` is between the same two texts and has other bytes.
    pub fn with(mut self, other: Whereabouts) -> Whereabouts {
        self.0.extend(other.0);
        Whereabouts::joined(self.0)
    }

    /// The range that `bytes` of the older text are in, when every one of them is there and they
    /// lie side by side in their old order; or `None`. An empty range is given back as it is, as it
    /// has no byte that could be gone.
    pub fn in_one_piece(&self, bytes: &Range<usize>) -> Option<Range<usize>> {
        if bytes.is_empty() {
            return Some(bytes.clone());
        }
        let stretch = self.0.get(first_past(&self.0, bytes.start))?;
        let has_all = stretch.old <= bytes.start && bytes.end <= stretch.old + stretch.len;
        has_all.then(|| {
            let start = stretch.now + (bytes.start - stretch.old);
            start..start + bytes.len()
        })
    }

    /// `stretches` in the old order of their bytes, those that go on from one another made one.
    fn joined(mut stretches: Vec<Stretch>) -> Whereabouts {
        stretches.sort_by_key(|stretch| stretch.old);
        stretches.dedup_by(|next, last| {
            let goes_on = last.goes_on_in(next);
            if goes_on {
                last.len += next.len;
            }
            goes_on
        });
        Whereabouts(stretches)
    }
}

/// The index of the first of `stretches` that ends past byte `old` of their older text.
fn first_past(stretches: &[Stretch], old: usize) -> usize {
    stretches.partition_point(|stretch| stretch.old + stretch.len <= old)
}

impl Stretch {
    /// The parts of the stretch that lie in one of `next`, each where that one has it.
    fn through(self, next: &[Stretch]) -> impl Iterator<Item = Stretch> {
        let end = self.now + self.len;
        next[first_past(next, self.now)..]
            .iter()
            .take_while(move |next| next.old < end)
            .map(move |next| self.part_in(next))
    }

    /// The part of the stretch in `next`, which overlaps it.
    fn part_in(self, next: &Stretch) -> Stretch {
        let start = self.now.max(next.old);
        let end = (self.now + self.len).min(next.old + next.len);
        Stretch {
            old: self.old + (start - self.now),
            now: next.now + (start - next.old),
            len: end - start,
        }
    }

    fn goes_on_in(&self, next: &Stretch) -> bool {
        self.old + self.len == next.old && self.now + self.len == next.now
    }
}
