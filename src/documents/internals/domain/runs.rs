//! What is under a block: the run of the blocks behind it that are deeper.

use std::collections::BTreeSet;

use crate::kernel::nesting::Nesting;

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::role::{Asking, AskingState, Begins, RoleKind};

impl Document {
    /// The shown block `number` with all that is under it, top first. Of an away one it is that alone.
    ///
    /// Below a note with a question and the answer to that, the run of the note is the three. A block with no role is at depth
    /// 0, and so are its neighbors in the code buffer: it is its whole run.
    pub fn run_of(&self, number: BlockNumber) -> Vec<BlockNumber> {
        let shown: Vec<BlockNumber> = self.blocks().map(Block::number).collect();
        let index = shown.iter().position(|shown| *shown == number);
        index.map_or(vec![number], |index| {
            shown[self.nesting().run_of(index)].to_vec()
        })
    }

    /// All that goes as a person takes the shown block `number` out, top first. For a note or code that is its run.
    ///
    /// What was asked and what was answered are one: it is the run of the question or the task, also where `number` is the
    /// answer. What goes on from that conversation goes too. A note that stands between them stays, and so does a follow-up
    /// that an agent is at work on.
    ///
    /// ```text
    /// 1  question  who reads it?
    /// 2    answer    It is `now`.
    /// 3  note      look at this again
    /// 4  question  and how often?   goes on from 1
    /// 5  question  what is a star?  begins anew
    /// ```
    ///
    /// With 1 or with 2 go 1, 2 and 4.
    pub fn goes_with(&self, number: BlockNumber) -> Vec<BlockNumber> {
        let shown: Vec<&Block> = self.blocks().collect();
        let nesting = self.nesting();
        let Some(index) = shown.iter().position(|block| block.number() == number) else {
            return vec![number];
        };
        let head = head_of_the_exchange(&shown, &nesting, index);
        let heads = with_what_goes_on_from(&shown, &nesting, head).into_iter();
        let runs = heads.flat_map(|head| nesting.run_of(head));
        runs.map(|index| shown[index].number()).collect()
    }

    /// The shown blocks that go as a person takes all out, top first: all but those that an agent is at work on, each with
    /// what it is under and what is under it. So no agent changes the code out of sight, and it is seen what it was asked about.
    pub fn all_but_those_at_work(&self) -> Vec<BlockNumber> {
        let shown: Vec<&Block> = self.blocks().collect();
        let nesting = self.nesting();
        let at_work = (0..shown.len()).filter(|index| is_at_work(shown[*index]));
        let stay = at_work.flat_map(|index| nesting.with_those_it_is_under(index));
        let stay: BTreeSet<usize> = stay.collect();
        let go = (0..shown.len()).filter(|index| !stay.contains(index));
        go.map(|index| shown[index].number()).collect()
    }

    /// The block that the block `number` is right under. `None` for one at depth 0, and for one that is not shown.
    pub fn above(&self, number: BlockNumber) -> Option<&Block> {
        let index = self.blocks().position(|shown| shown.number() == number)?;
        self.blocks().nth(self.nesting().above(index)?)
    }

    /// The run of each of `blocks`, each block once.
    pub(super) fn runs_of(&self, blocks: &[BlockNumber]) -> Vec<BlockNumber> {
        let mut named = BTreeSet::new();
        let runs = blocks.iter().flat_map(|block| self.run_of(*block));
        runs.filter(|block| named.insert(*block)).collect()
    }

    /// How the shown blocks are nested, by their depths.
    pub(super) fn nesting(&self) -> Nesting {
        Nesting::of(self.blocks().map(depth_given))
    }
}

/// The depth on the block's role, which is read as at most one more than that of the block above. 0 where it has none.
pub(super) fn depth_given(block: &Block) -> usize {
    block.role().map_or(0, |role| role.depth)
}

/// What the block at `index` was asked in, or is itself. An answer belongs to the question or the task that it is under.
fn head_of_the_exchange(shown: &[&Block], nesting: &Nesting, index: usize) -> usize {
    let is_an_answer = matches!(kind_of(shown[index]), Some(RoleKind::Answer));
    let above = nesting.above(index).filter(|_| is_an_answer);
    let asked_in = above.filter(|above| asking_of(shown[*above]).is_some());
    asked_in.unwrap_or(index)
}

/// The questions and the tasks that go on from the one at `head`, straight or from another that does, top first,
/// and that one before them. They are as deep and under the same block. None that is at work is among them.
fn with_what_goes_on_from(shown: &[&Block], nesting: &Nesting, head: usize) -> Vec<usize> {
    let depth = nesting.depth(head);
    let beside = (head..shown.len()).take_while(|index| nesting.depth(*index) >= depth);
    let beside: Vec<usize> = beside
        .filter(|index| nesting.depth(*index) == depth)
        .collect();
    let after_the_head = beside.iter().enumerate().skip(1);
    after_the_head.fold(vec![head], |mut together, (at, index)| {
        let from = goes_on_from(shown, &beside[..at], *index);
        if from.is_some_and(|from| together.contains(&from)) && !is_at_work(shown[*index]) {
            together.push(*index);
        }
        together
    })
}

/// Which of `above`, top first, the question or the task at `index` goes on from: the nearest that had its answer as this one
/// was sent, or that has it now where this one was not sent yet. One that was put in between since is not it.
fn goes_on_from(shown: &[&Block], above: &[usize], index: usize) -> Option<usize> {
    let asking = asking_of(shown[index]).filter(|asking| asking.begins == Begins::FromAbove)?;
    let sent = match asking.state {
        AskingState::Open => None,
        AskingState::AtWork { .. } | AskingState::Done { .. } | AskingState::Failed { .. } => {
            asking.sent.map(|sent| sent.at)
        }
    };
    let had_its_answer = |other: &&usize| match asking_of(shown[**other]).map(|other| &other.state)
    {
        Some(AskingState::Done {
            at,
            conversation: Some(_),
        }) => at.zip(sent).is_none_or(|(done, sent)| done <= sent),
        _ => false,
    };
    above.iter().rev().find(had_its_answer).copied()
}

fn is_at_work(block: &Block) -> bool {
    asking_of(block).is_some_and(|asking| matches!(asking.state, AskingState::AtWork { .. }))
}

fn asking_of(block: &Block) -> Option<&Asking> {
    kind_of(block)?.asking()
}

fn kind_of(block: &Block) -> Option<&RoleKind> {
    block.role().map(|role| &role.kind)
}
