//! What a stretch went through, a change to its file or a finding, one after another, and what that did
//! to a range that was measured before it.

use std::collections::{VecDeque, vec_deque};
use std::ops::Range;
use std::sync::Arc;

use crate::kernel::hash::Version;
use crate::workspace::{LastChange, WholeLines};

use super::block_change::BlockChange;
use super::block_text_edit::BlockTextEdit;
use super::finding::{BytesFound, FindingNumber, InABlock};
use super::stretch::{Edges, Guess};

/// How many changes and findings, counted together, an edit in a stretch may have been measured before.
const KEPT: usize = 256;

/// Which text a stretch had: that of its file at `version`, with the change `last_change` in it and none
/// later, between the edges that the finding `finding` left. No two texts of a stretch have all three alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub version: Version,
    pub last_change: LastChange,
    pub finding: FindingNumber,
}

impl Moment {
    /// Whether `edit` says that it is measured in this text.
    pub fn is_named_by(&self, edit: &BlockTextEdit) -> bool {
        edit.last_change == self.last_change
            && edit.finding == self.finding
            && edit.version.fits(&self.version.hash())
    }
}

/// What one change did to a block, and where it left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub change: BlockChange,
    /// The last change that the block had followed before this one.
    pub last_change_before: LastChange,
    /// How many bytes the block had before the change.
    pub length_before: usize,
    /// The block after the change.
    pub measured: WholeLines,
    /// What is known of the block's edges after the change.
    pub edges: Edges,
    /// What a guess in the change did to the block, whatever was known of the edges before.
    pub guess: Guess,
}

impl Step {
    /// Where `range`, measured in the block before the change, is after it. `None` when the change touched it
    /// (see `BlockEdit::moves`), or was a guess that took its place.
    ///
    /// A point is never touched by an edit seen as it happened, as it stays where the text was. A guess says
    /// only what bytes went and came. When it takes a function and puts another there, a key from inside the
    /// first would land in the second. So through a guess that reached over the block's edges a point stays
    /// beside a byte that was kept, or is touched.
    fn moves(&self, range: Range<usize>) -> Option<Range<usize>> {
        let mut edits = self.change.edits.iter();
        match &self.guess {
            Guess::Elsewhere | Guess::Inside => {
                edits.try_fold(range, |range, edit| edit.moves(&range))
            }
            Guess::HeldOrCrossed { places_taken } => {
                let mut taken = places_taken.iter();
                let is_taken = taken.any(|places| places.contains(&range.start));
                let start = (!is_taken).then_some(range)?;
                edits.try_fold(start, |range, edit| edit.moves_beside_what_is_kept(&range))
            }
        }
    }
}

/// One thing that a stretch went through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passed {
    Change(Arc<Step>),
    Finding(Arc<FindingPassed>),
}

/// A finding that moved an edge of a block of the stretch's file, not always one of the stretch itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindingPassed {
    /// The text that the stretch had before the finding, and its length. `None` when it had none, as it was
    /// made by the finding or was nowhere.
    pub before: Option<(Moment, usize)>,
    pub found: BytesFound,
}

impl Passed {
    /// The text that the stretch had before this, and how many bytes long it was.
    fn text_before(&self) -> Option<(Moment, usize)> {
        match self {
            Passed::Change(step) => {
                let moment = Moment {
                    version: step.change.old,
                    last_change: step.last_change_before,
                    finding: step.change.finding,
                };
                Some((moment, step.length_before))
            }
            Passed::Finding(finding) => finding.before,
        }
    }

    fn is_the_finding(&self, number: FindingNumber) -> bool {
        matches!(self, Passed::Finding(finding) if finding.found.number == number)
    }
}

/// What a stretch went through since it was last nowhere, oldest first, at most [`KEPT`] of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AllPassed(VecDeque<Passed>);

impl AllPassed {
    /// Puts `passed` last, and forgets the oldest past [`KEPT`].
    pub fn remember(&mut self, passed: Passed) {
        self.0.push_back(passed);
        if self.0.len() > KEPT {
            self.0.pop_front();
        }
    }

    /// All since the text that `edit` is measured in, or `None` when that is not known any more.
    pub fn since(&self, edit: &BlockTextEdit) -> Option<StillToPass<'_>> {
        self.all_from(|passed| {
            let text = passed.text_before();
            text.is_some_and(|(moment, _)| moment.is_named_by(edit))
        })
    }

    /// All after the finding `number`, or `None` when that is not known any more.
    pub fn after_the_finding(&self, number: FindingNumber) -> Option<StillToPass<'_>> {
        let mut rest = self.all_from(|passed| passed.is_the_finding(number))?;
        rest.0.next();
        Some(rest)
    }

    fn all_from(&self, is_the_first: impl Fn(&Passed) -> bool) -> Option<StillToPass<'_>> {
        let first = self.0.iter().position(is_the_first)?;
        Some(StillToPass(self.0.range(first..)))
    }

    /// The changes after `last`, oldest first.
    pub fn changes_after(&self, last: LastChange) -> impl Iterator<Item = &BlockChange> {
        let changes = self.0.iter().filter_map(|passed| match passed {
            Passed::Change(step) => Some(&step.change),
            Passed::Finding(_) => None,
        });
        changes.filter(move |change| !last.holds(change.number))
    }
}

/// What a range of a stretch has still to go through until it is one of the text now.
#[derive(Clone, Debug, Default)]
pub struct StillToPass<'a>(vec_deque::Iter<'a, Passed>);

/// Where a range is that went as far as its stretch can tell.
pub enum Brought<'a> {
    /// In the stretch's text now.
    ToNow(InABlock),
    /// In its text just before this finding, which says who holds the bytes after it.
    ToAFinding(&'a BytesFound, OnItsWay),
}

impl<'a> StillToPass<'a> {
    /// How long the text was that this starts from, or `None` when nothing is left: then it is the text now.
    pub fn length_at_the_start(&self) -> Option<usize> {
        let next = self.0.clone().next()?;
        next.text_before().map(|(_, length)| length)
    }

    /// `range` taken through the changes there are up to the next finding. `None` when one of them touched
    /// it (see `Step::moves`).
    pub fn bring(mut self, range: OnItsWay) -> Option<Brought<'a>> {
        match self.0.next() {
            None => Some(Brought::ToNow(range.at)),
            Some(Passed::Finding(finding)) => Some(Brought::ToAFinding(&finding.found, range)),
            Some(Passed::Change(step)) => {
                let moved = range.through(step)?;
                self.bring(moved)
            }
        }
    }
}

/// A range on its way from the text it was measured in to the text now, and the block it is in so far.
pub struct OnItsWay {
    pub at: InABlock,
    a_finding_may_put_it: InWhichBlock,
}

/// Where a finding may put a range.
#[derive(Clone, Copy)]
enum InWhichBlock {
    /// In whichever block has its bytes.
    Any,
    /// In the one it is in. A guess touched that block: it says what bytes went and came, and those it kept
    /// may be alike by chance. When an agent takes a helper out of the function of a block, some letters of
    /// the function are then in the helper, and a key from before does not belong there.
    TheSame,
}

impl OnItsWay {
    pub fn starting_at(at: InABlock) -> OnItsWay {
        OnItsWay {
            at,
            a_finding_may_put_it: InWhichBlock::Any,
        }
    }

    /// Where it is after `step`, or `None` when that touched it.
    fn through(self, step: &Step) -> Option<OnItsWay> {
        let range = step.moves(self.at.range)?;
        Some(OnItsWay {
            at: InABlock { range, ..self.at },
            a_finding_may_put_it: match step.guess {
                Guess::Elsewhere => self.a_finding_may_put_it,
                Guess::Inside | Guess::HeldOrCrossed { .. } => InWhichBlock::TheSame,
            },
        })
    }

    /// The parts it is in after a finding, down the file. `None` when one is nowhere, or in a block that it may
    /// not be put in.
    pub fn after_the_finding(self, found: &BytesFound) -> Option<Vec<OnItsWay>> {
        let parts = found.where_is(&self.at.range)?;
        let may_be_there = |part: &InABlock| match self.a_finding_may_put_it {
            InWhichBlock::Any => true,
            InWhichBlock::TheSame => part.block == self.at.block,
        };
        let on_their_way = |at| OnItsWay { at, ..self };
        parts
            .iter()
            .all(may_be_there)
            .then(|| parts.into_iter().map(on_their_way).collect())
    }
}
