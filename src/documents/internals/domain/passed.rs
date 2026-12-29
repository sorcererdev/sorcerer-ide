//! What a stretch went through, a change to its file or a finding, one after another, and what that did
//! to a range that was measured before it.

use std::collections::{VecDeque, vec_deque};
use std::ops::Range;
use std::sync::Arc;

use crate::kernel::hash::Version;
use crate::workspace::{LastChange, WholeLines};

use super::block_change::BlockChange;
use super::block_text_edit::BlockTextEdit;
use super::finding::{BytesFound, FindingNumber};
use super::stretch::Edges;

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
    /// What the change did to the edges, whatever was known of them before: `Guessed` when a guess in it
    /// held the block or crossed an edge. A text typed in the block later makes its edges count as kept,
    /// and an edit from before the guess is no surer for it.
    pub edges_by_it_alone: Edges,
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
    ToNow(Range<usize>),
    /// In its text just before this finding, which says who holds the bytes after it.
    ToAFinding(&'a BytesFound, Range<usize>),
}

impl<'a> StillToPass<'a> {
    /// How long the text was that this starts from, or `None` when nothing is left: then it is the text now.
    pub fn length_at_the_start(&self) -> Option<usize> {
        let next = self.0.clone().next()?;
        next.text_before().map(|(_, length)| length)
    }

    /// `range` taken through the changes there are up to the next finding. `None` when one of them touched
    /// it (see `BlockEdit::moves`), and when one was a guess that held or crossed the stretch and a finding
    /// came after it.
    ///
    /// Such a guess says what bytes went and came, not in which function they are. Until the finding the
    /// range is in its stretch all the same. The finding then puts the stretch where its node is, and nobody
    /// knows where in it the range was meant.
    pub fn bring(self, range: Range<usize>) -> Option<Brought<'a>> {
        self.bring_on(range, Edges::Kept)
    }

    /// The same, where `so_far` says what the changes passed already did to the stretch's edges.
    fn bring_on(mut self, range: Range<usize>, so_far: Edges) -> Option<Brought<'a>> {
        match self.0.next() {
            None => Some(Brought::ToNow(range)),
            Some(Passed::Finding(finding)) => {
                (so_far == Edges::Kept).then_some(Brought::ToAFinding(&finding.found, range))
            }
            Some(Passed::Change(step)) => {
                let mut edits = step.change.edits.iter();
                let moved = edits.try_fold(range, |range, edit| edit.moves(&range))?;
                let so_far = match so_far {
                    Edges::Kept => step.edges_by_it_alone,
                    Edges::Guessed => Edges::Guessed,
                };
                self.bring_on(moved, so_far)
            }
        }
    }
}
