//! The list of the notes as it is read: where a new block goes, and which conversation one goes on from.

use std::iter;

use crate::agents::ConversationId;
use crate::documents::{
    AskingState, Begins, BlockListed, BlockNumber, Place, RoleKind, ShownOrAway,
};

/// The blocks that are shown, one below the other.
///
/// ```text
/// 1  text         the clock is read twice
/// 2  question     who reads it?
/// 3  answer of 2  It is `now`.
/// 4  text         the stars
/// ```
///
/// 2 and 3 are one exchange. All else stands alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesList(Vec<BlockListed>);

/// What a person makes in the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToMake {
    AText,
    AQuestion,
    ATask,
}

impl NotesList {
    /// Reads the list that the document has. A block that is away is none of it.
    pub fn of(blocks: Vec<BlockListed>) -> NotesList {
        let shown = blocks.into_iter();
        let shown = shown.filter(|block| block.is == ShownOrAway::Shown);
        NotesList(shown.collect())
    }

    pub fn block(&self, number: BlockNumber) -> Option<&BlockListed> {
        self.0.iter().find(|shown| shown.number == number)
    }

    /// Where a new block goes that is made, or code that is put in, with the cursor in `at`: right below that, and below the
    /// whole exchange where it is in one. With no such block it goes to the end.
    pub fn place_for(&self, at: Option<BlockNumber>) -> Place {
        let here = at.and_then(|number| self.block(number));
        here.map_or(Place::Bottom, |block| Place::Behind(block.number))
    }

    /// What a question or a task begins with that is made with the cursor in `at`: on a question, a task or an answer it goes
    /// on from that exchange. On a text and on code it begins anew.
    pub fn begins_at(&self, at: Option<BlockNumber>) -> Begins {
        let here = at.and_then(|number| self.block(number));
        let asked_in = here.and_then(|block| match &block.role.as_ref()?.kind {
            RoleKind::Question(_) | RoleKind::Task(_) => Some(block.number),
            RoleKind::Answer { of } => of.filter(|asked| self.block(*asked).is_some()),
            RoleKind::Text | RoleKind::Code { .. } => None,
        });
        asked_in.map_or(Begins::Anew, Begins::From)
    }

    /// The conversation that the block `number` goes on from: that of the question or the task that it begins from, and where
    /// that one never came to its end, that of the one before it.
    ///
    /// ```text
    /// 1  question          who reads it?   done
    /// 2  answer of 1       It is `now`.
    /// 3  question, from 1  and how often?  failed
    /// 4  question, from 3  only once?
    /// ```
    ///
    /// Block 4 goes on from 1. `None` for one that begins anew, and where one on the way is not there any more.
    pub fn goes_on_from(&self, number: BlockNumber) -> Option<&ConversationId> {
        let earlier = |block: &&BlockListed| self.block(begins_from(block)?);
        let asked_before = iter::successors(self.block(number), earlier).skip(1);
        // A store that was written by hand can have two that begin from each other.
        let mut asked_before = asked_before.take(self.0.len());
        asked_before.find_map(conversation_of)
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockListed> {
        self.0.iter()
    }
}

/// The question or the task that this one goes on from. Any other block asks for nothing, so it goes on from nothing.
fn begins_from(block: &BlockListed) -> Option<BlockNumber> {
    match block.role.as_ref()?.kind.asking()?.begins {
        Begins::Anew => None,
        Begins::From(number) => Some(number),
    }
}

/// The conversation of a question or a task that is done. What failed or was stopped has none to go on from.
fn conversation_of(block: &BlockListed) -> Option<&ConversationId> {
    match &block.role.as_ref()?.kind.asking()?.state {
        AskingState::Done { conversation, .. } => conversation.as_ref(),
        _ => None,
    }
}
