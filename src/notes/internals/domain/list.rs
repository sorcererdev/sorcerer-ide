//! The list of the notes as it is read: where a new block goes, and what stands above one.

use crate::agents::ConversationId;
use crate::documents::{
    Asking, AskingState, Begins, BlockListed, BlockNumber, Place, RoleKind, ShownOrAway,
};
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

    /// Where code goes that is put in with the cursor in `at`. On a note, and on what is not sent or failed, it goes below all
    /// that is under that, one deeper. On code it goes below that and all under it, as deep. On an exchange with an agent it
    /// goes below the whole of it, as deep as what was asked. With no such block it goes to the end.
    pub fn place_for_code(&self, at: Option<BlockNumber>) -> Place {
        let Some(at) = at.and_then(|number| self.index_of(number)) else {
            return Place::Bottom;
        };
        let here = &self.shown[at];
        match here.role.as_ref().map(|role| &role.kind) {
            Some(RoleKind::Question(asking) | RoleKind::Task(asking)) if is_to_send(asking) => {
                Place::LastUnder(here.number)
            }
            Some(RoleKind::Question(_) | RoleKind::Task(_) | RoleKind::Answer) => {
                Place::Behind(self.head_of_the_exchange(at))
            }
            Some(RoleKind::Note) => Place::LastUnder(here.number),
            Some(RoleKind::Code) | None => Place::Behind(here.number),
        }
    }

    /// The blocks above `number`, the nearest first.
    pub fn above(&self, number: BlockNumber) -> impl Iterator<Item = &BlockListed> {
        let end = self.index_of(number).unwrap_or(0);
        self.shown[..end].iter().rev()
    }

    /// The blocks from `first` to the one above `number`, the nearest first.
    pub fn since(
        &self,
        first: BlockNumber,
        number: BlockNumber,
    ) -> impl Iterator<Item = &BlockListed> {
        let begin = self.index_of(first).unwrap_or(0);
        let end = self.index_of(number).unwrap_or(begin).max(begin);
        self.shown[begin..end].iter().rev()
    }

    /// What a question or a task begins with that is made with the cursor in `at`: on what was asked or answered it goes on
    /// from that.
    pub fn begins_at(&self, at: Option<BlockNumber>) -> Begins {
        let here = at.and_then(|number| self.block(number));
        let role = here.and_then(|block| block.role.as_ref());
        match role {
            Some(role) if is_of_an_exchange(&role.kind) => Begins::FromAbove,
            _ => Begins::Anew,
        }
    }

    /// The block that `number` goes on from, and its conversation: of the questions and tasks above it, as deep and under
    /// the same block, the nearest that is done and has one.
    ///
    /// ```text
    /// 1  question  who reads it?   done
    /// 2    answer    It is `now`.
    /// 3  question  and how often?  failed
    /// 4  question  only once?
    /// ```
    ///
    /// Block 4 goes on from 1, as the agent of 3 never came to its end. `None` for one that begins anew.
    pub fn goes_on_from(&self, number: BlockNumber) -> Option<(BlockNumber, &ConversationId)> {
        let at = self.index_of(number)?;
        if begins_with(&self.shown[at]) == Begins::Anew {
            return None;
        }
        let first_beside = self.nesting.above(at).map_or(0, |under| under + 1);
        let depth = self.nesting.depth(at);
        let beside = (first_beside..at).filter(|other| self.nesting.depth(*other) == depth);
        let mut nearest_first = beside.rev().map(|index| &self.shown[index]);
        nearest_first.find_map(|block| Some((block.number, conversation_of(block)?)))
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

/// Whether a person can still send it, or send it again.
fn is_to_send(asking: &Asking) -> bool {
    matches!(asking.state, AskingState::Open | AskingState::Failed { .. })
}

/// What a question or a task begins with. Any other block asks for nothing, so it goes on from nothing.
fn begins_with(block: &BlockListed) -> Begins {
    match block.role.as_ref().map(|role| &role.kind) {
        Some(RoleKind::Question(asking) | RoleKind::Task(asking)) => asking.begins,
        _ => Begins::Anew,
    }
}

/// The conversation of a question or a task that is done. What failed or was stopped has none to go on from.
fn conversation_of(block: &BlockListed) -> Option<&ConversationId> {
    let (RoleKind::Question(asking) | RoleKind::Task(asking)) = &block.role.as_ref()?.kind else {
        return None;
    };
    match &asking.state {
        AskingState::Done { conversation, .. } => conversation.as_ref(),
        _ => None,
    }
}
