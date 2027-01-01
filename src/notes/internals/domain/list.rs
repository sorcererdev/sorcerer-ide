//! The list of the notes as it is read: what is under a block, where a new one goes, and what stands above one.

use std::ops::Range;

use crate::documents::{BlockListed, BlockNumber, Place, RoleKind, ShownOrAway};

/// The blocks that are shown, each at the depth that it is read at.
///
/// ```text
/// 1  note      the clock is read twice
/// 2    question  who reads it?
/// 3      answer    It is `now`.
/// 4  note      the stars
/// ```
///
/// Under block 1 are 2 and 3, which are deeper, and 2 and 3 are one exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesList(Vec<Shown>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    block: BlockListed,
    /// At most one more than that of the block above, whatever its role says.
    depth: usize,
}

/// Where a new block goes, and how deep it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub place: Place,
    pub depth: usize,
}

/// What a person makes in the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToMake {
    ANote,
    AQuestion,
    ATask,
}

impl NotesList {
    /// Reads the list that the document has. A block that is away is none of it.
    pub fn of(blocks: Vec<BlockListed>) -> NotesList {
        let shown = blocks
            .into_iter()
            .filter(|block| block.is == ShownOrAway::Shown);
        let read = shown.scan(0, |deepest, block| {
            let given = block.role.as_ref().map_or(0, |role| role.depth);
            let depth = given.min(*deepest);
            *deepest = depth + 1;
            Some(Shown { block, depth })
        });
        NotesList(read.collect())
    }

    pub fn block(&self, number: BlockNumber) -> Option<&BlockListed> {
        let index = self.index_of(number)?;
        Some(&self.0[index].block)
    }

    /// Where a new block goes that is made with the cursor in `at`. On a note or on code it goes below all that is under
    /// that, a question or a task one deeper. On what was asked or answered it goes below the whole exchange, as deep as
    /// that. With no such block it goes to the end.
    pub fn spot_for(&self, what: ToMake, at: Option<BlockNumber>) -> Spot {
        let Some(at) = at.and_then(|number| self.index_of(number)) else {
            return Spot {
                place: Place::Bottom,
                depth: 0,
            };
        };
        let (head, deeper) = match (&self.0[at].block.role, what) {
            (Some(role), _) if is_of_an_exchange(&role.kind) => (self.head_of_the_exchange(at), 0),
            (_, ToMake::ANote) => (at, 0),
            (_, ToMake::AQuestion | ToMake::ATask) => (at, 1),
        };
        self.below_the_run_of(head, deeper)
    }

    /// Where the answer to `number` goes: below all that is under it, one deeper. `None` when it is not shown.
    pub fn spot_of_the_answer(&self, number: BlockNumber) -> Option<Spot> {
        Some(self.below_the_run_of(self.index_of(number)?, 1))
    }

    /// The blocks above `number`, the nearest first.
    pub fn above(&self, number: BlockNumber) -> impl Iterator<Item = &BlockListed> {
        let end = self.index_of(number).unwrap_or(0);
        self.0[..end].iter().rev().map(|shown| &shown.block)
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockListed> {
        self.0.iter().map(|shown| &shown.block)
    }

    fn index_of(&self, number: BlockNumber) -> Option<usize> {
        self.0.iter().position(|shown| shown.block.number == number)
    }

    /// The block at `index` with all that is under it: those after it, up to the first that is not deeper.
    fn run_of(&self, index: usize) -> Range<usize> {
        let depth = self.0[index].depth;
        let after = &self.0[index + 1..];
        let deeper = after.iter().take_while(|shown| shown.depth > depth);
        index..index + 1 + deeper.count()
    }

    fn below_the_run_of(&self, index: usize, deeper: usize) -> Spot {
        let last = self.run_of(index).end - 1;
        Spot {
            place: Place::Below(self.0[last].block.number),
            depth: self.0[index].depth + deeper,
        }
    }

    /// What the block at `index` was asked in, or is itself. An answer belongs to the nearest block above that is less deep.
    fn head_of_the_exchange(&self, index: usize) -> usize {
        let Shown { block, depth } = &self.0[index];
        let is_an_answer =
            matches!(&block.role, Some(role) if matches!(role.kind, RoleKind::Answer));
        if !is_an_answer {
            return index;
        }
        let above = self.0[..index].iter().rposition(|it| it.depth < *depth);
        above.unwrap_or(index)
    }
}

fn is_of_an_exchange(kind: &RoleKind) -> bool {
    matches!(
        kind,
        RoleKind::Question(_) | RoleKind::Task(_) | RoleKind::Answer
    )
}
