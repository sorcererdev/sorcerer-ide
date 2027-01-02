//! The blocks of a store of format 1 to 8, where each was so deep and was under the one above it that was less deep. It is the
//! one place that reads a depth.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::closing::Shut;
use crate::documents::internals::domain::kept_document::KeptBlock;
use crate::documents::internals::domain::role::{Asking, AskingState, Begins, Role, RoleKind};

/// A block as such a store had it.
pub struct OldBlock {
    /// Its role says nothing yet of the question that it is of, or of what it goes on from. It is closed where what was under
    /// it was folded away.
    pub block: KeptBlock,
    pub depth: usize,
    /// Whether it went on from what was asked above it.
    pub goes_on_from_above: bool,
}

/// The blocks as they are kept now, in the order that they had. Only what an exchange was made of says so still.
///
/// ```text
/// question           1  question
///   answer       ->  2  answer of 1
/// question, from     3  question, from 1
///   above
///   text             4  text
/// ```
///
/// - An answer right under a question or a task is of that one. So is code right under such an answer, and code right under a
///   task that is not open: a task changed it, so it is closed.
/// - What went on from above goes on from the nearest question or task above it that was as deep and under the same block,
///   done or not.
/// - What was folded away is closed, and what it was folded under is open.
pub fn flat(blocks: Vec<OldBlock>) -> Vec<KeptBlock> {
    let old = OldList::of(blocks);
    let indices = 0..old.blocks.len();
    indices.map(|index| old.as_kept_now(index)).collect()
}

/// The blocks as they were nested.
struct OldList {
    blocks: Vec<OldBlock>,
    nesting: Nesting,
    folded_away: BTreeSet<usize>,
}

impl OldList {
    fn of(blocks: Vec<OldBlock>) -> OldList {
        let nesting = Nesting::of(blocks.iter().map(|old| old.depth));
        let folded = (0..blocks.len()).filter(|index| blocks[*index].block.shut == Shut::Closed);
        let folded_away = folded.flat_map(|index| nesting.under(index));
        OldList {
            folded_away: folded_away.collect(),
            nesting,
            blocks,
        }
    }

    fn as_kept_now(&self, index: usize) -> KeptBlock {
        let OldBlock { block, .. } = &self.blocks[index];
        let role = block.role.as_ref().map(|role| Role {
            kind: self.kind_now(index, &role.kind),
        });
        let was_changed = matches!(
            role.as_ref().map(|role| &role.kind),
            Some(RoleKind::Code { of: Some(_) })
        );
        let shut = if was_changed || self.folded_away.contains(&index) {
            Shut::Closed
        } else {
            Shut::Open
        };
        KeptBlock {
            role,
            shut,
            ..block.clone()
        }
    }

    fn kind_now(&self, index: usize, kind: &RoleKind) -> RoleKind {
        let begins = self.goes_on_from(index);
        let begins = begins.map_or(Begins::Anew, Begins::From);
        match kind.clone() {
            RoleKind::Text => RoleKind::Text,
            RoleKind::Question(asking) => RoleKind::Question(Asking { begins, ..asking }),
            RoleKind::Task(asking) => RoleKind::Task(Asking { begins, ..asking }),
            RoleKind::Answer { .. } => RoleKind::Answer {
                of: self.answered_by(index),
            },
            RoleKind::Code { .. } => RoleKind::Code {
                of: self.changed_by(index),
            },
        }
    }

    /// What the answer at `index` was right under, where that asks for something.
    fn answered_by(&self, index: usize) -> Option<BlockNumber> {
        let above = self.nesting.above(index)?;
        self.asks(above).then(|| self.number(above))
    }

    /// The question or the task of which the code at `index` is a result.
    fn changed_by(&self, index: usize) -> Option<BlockNumber> {
        let above = self.nesting.above(index)?;
        match self.kind(above)? {
            RoleKind::Answer { .. } => self.answered_by(above),
            RoleKind::Task(asking) if asking.state != AskingState::Open => Some(self.number(above)),
            _ => None,
        }
    }

    fn goes_on_from(&self, index: usize) -> Option<BlockNumber> {
        if !self.blocks[index].goes_on_from_above {
            return None;
        }
        let under = self.nesting.above(index);
        let first_beside = under.map_or(0, |under| under + 1);
        let mut above = (first_beside..index).rev();
        let from = above.find(|other| self.nesting.above(*other) == under && self.asks(*other));
        from.map(|from| self.number(from))
    }

    fn asks(&self, index: usize) -> bool {
        self.kind(index).is_some_and(|kind| kind.asking().is_some())
    }

    fn kind(&self, index: usize) -> Option<&RoleKind> {
        self.blocks[index]
            .block
            .role
            .as_ref()
            .map(|role| &role.kind)
    }

    fn number(&self, index: usize) -> BlockNumber {
        self.blocks[index].block.number
    }
}

/// The depths of a list as they were read. Each is at most one more than that of the block above it, whatever was written, so
/// each block that is not at depth 0 is under one of the blocks above it.
///
/// ```text
/// written  read
/// 0        0     a
/// 3        1       b
/// 2        2         c
/// 1        1       d
/// 0        0     e
/// ```
///
/// Under `a` are `b`, `c` and `d`.
struct Nesting(Vec<usize>);

impl Nesting {
    fn of(written: impl IntoIterator<Item = usize>) -> Nesting {
        let read = written.into_iter().scan(0, |deepest, written| {
            let depth = written.min(*deepest);
            *deepest = depth + 1;
            Some(depth)
        });
        Nesting(read.collect())
    }

    /// All that is under the block at `index`: those behind it, up to the first that is not deeper.
    fn under(&self, index: usize) -> Range<usize> {
        let behind = &self.0[index + 1..];
        let deeper = behind.iter().take_while(|other| **other > self.0[index]);
        index + 1..index + 1 + deeper.count()
    }

    /// The block that the one at `index` is under: the nearest above it that is less deep. `None` at depth 0.
    fn above(&self, index: usize) -> Option<usize> {
        let depth = self.0[index];
        self.0[..index].iter().rposition(|other| *other < depth)
    }
}
