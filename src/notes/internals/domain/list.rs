//! The list of the notes as it is read: where a new block goes, and what stands above one.

use crate::documents::{BlockListed, BlockNumber, Place, RoleKind, ShownOrAway};
use crate::kernel::nesting::Nesting;

/// The blocks that are shown, and how they are nested.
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
pub struct NotesList {
    shown: Vec<BlockListed>,
    nesting: Nesting,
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
        let shown = blocks.into_iter();
        let shown = shown.filter(|block| block.is == ShownOrAway::Shown);
        let shown: Vec<BlockListed> = shown.collect();
        let given = shown.iter().map(|block| block.role.as_ref());
        let nesting = Nesting::of(given.map(|role| role.map_or(0, |role| role.depth)));
        NotesList { shown, nesting }
    }

    pub fn block(&self, number: BlockNumber) -> Option<&BlockListed> {
        Some(&self.shown[self.index_of(number)?])
    }

    /// Where a new block goes that is made with the cursor in `at`. On a note or on code it goes below all that is under
    /// that, a question or a task one deeper. On what was asked or answered it goes below the whole exchange, as deep as
    /// that. With no such block it goes to the end.
    pub fn place_for(&self, what: ToMake, at: Option<BlockNumber>) -> Place {
        let Some(at) = at.and_then(|number| self.index_of(number)) else {
            return Place::Bottom;
        };
        let here = &self.shown[at];
        match (&here.role, what) {
            (Some(role), _) if is_of_an_exchange(&role.kind) => {
                Place::Behind(self.head_of_the_exchange(at))
            }
            (_, ToMake::ANote) => Place::Behind(here.number),
            (_, ToMake::AQuestion | ToMake::ATask) => Place::LastUnder(here.number),
        }
    }

    /// The blocks above `number`, the nearest first.
    pub fn above(&self, number: BlockNumber) -> impl Iterator<Item = &BlockListed> {
        let end = self.index_of(number).unwrap_or(0);
        self.shown[..end].iter().rev()
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockListed> {
        self.shown.iter()
    }

    fn index_of(&self, number: BlockNumber) -> Option<usize> {
        self.shown.iter().position(|shown| shown.number == number)
    }

    /// What the block at `index` was asked in, or is itself. An answer belongs to the block that it is under.
    fn head_of_the_exchange(&self, index: usize) -> BlockNumber {
        let role = self.shown[index].role.as_ref();
        let is_an_answer = role.is_some_and(|role| matches!(role.kind, RoleKind::Answer));
        let asked_in = self.nesting.above(index).filter(|_| is_an_answer);
        self.shown[asked_in.unwrap_or(index)].number
    }
}

fn is_of_an_exchange(kind: &RoleKind) -> bool {
    matches!(
        kind,
        RoleKind::Question(_) | RoleKind::Task(_) | RoleKind::Answer
    )
}
