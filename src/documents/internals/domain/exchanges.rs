//! Exchanges: a question or a task with its answer and the code that it changed. They are always in one piece.

use std::collections::{BTreeMap, BTreeSet};

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::role::{AskingState, RoleKind};

/// The questions and the tasks of a document, shown and away.
pub(super) struct Heads(BTreeSet<BlockNumber>);

impl Heads {
    fn among(blocks: &[Block]) -> Heads {
        let asked = blocks.iter().filter(|block| {
            let role = block.role();
            role.is_some_and(|role| role.kind.asking().is_some())
        });
        Heads(asked.map(Block::number).collect())
    }

    /// The question or the task that `block` is of, where that one is in the document.
    fn above(&self, block: &Block) -> Option<BlockNumber> {
        let of = block.role().and_then(|role| role.kind.of());
        of.filter(|head| self.0.contains(head))
    }

    /// The first block of the exchange that `block` is in. A block that stands alone is its own.
    pub fn of(&self, block: &Block) -> BlockNumber {
        self.above(block).unwrap_or(block.number())
    }
}

impl Document {
    /// The document with `blocks`, shown and away, in this order, but for what would tear an exchange apart. This is the one
    /// place where a document gets another order or other blocks.
    pub(super) fn with_order(self, blocks: Vec<Block>) -> Document {
        Document {
            blocks: in_one_piece(blocks),
            ..self
        }
    }

    /// The shown blocks of the exchange that the block `number` is in, top first. A text, and code that a person put there,
    /// is one alone. So is a block that is not in the document.
    pub fn exchange_of(&self, number: BlockNumber) -> Vec<BlockNumber> {
        let heads = self.heads();
        let head = self.shown_or_away(number).map(|block| heads.of(block));
        let shown = self.blocks().filter(|block| Some(heads.of(block)) == head);
        let shown: Vec<BlockNumber> = shown.map(Block::number).collect();
        if shown.is_empty() {
            vec![number]
        } else {
            shown
        }
    }

    /// All that goes as a person takes the shown block `number` out, top first: the whole exchange with a question, a task or
    /// an answer, and that block alone with any other.
    ///
    /// ```text
    /// 1  question        who reads it?
    /// 2  answer of 1     It is `now`.
    /// 3  task            name it in the comment
    /// 4  code of 3
    /// ```
    ///
    /// With 1 or with 2 go 1 and 2, with 3 go 3 and 4, and with 4 goes 4. What goes on from a conversation that goes stays: it
    /// is an exchange of its own.
    pub fn goes_with(&self, number: BlockNumber) -> Vec<BlockNumber> {
        let role = self.shown_or_away(number).and_then(Block::role);
        match role.map(|role| &role.kind) {
            Some(RoleKind::Question(_) | RoleKind::Task(_) | RoleKind::Answer { .. }) => {
                self.exchange_of(number)
            }
            Some(RoleKind::Text | RoleKind::Code { .. }) | None => vec![number],
        }
    }

    /// What goes with each of `blocks`, each block once.
    pub(super) fn all_that_goes_with(&self, blocks: &[BlockNumber]) -> Vec<BlockNumber> {
        let mut named = BTreeSet::new();
        let all = blocks.iter().flat_map(|block| self.goes_with(*block));
        all.filter(|block| named.insert(*block)).collect()
    }

    /// The shown blocks that go as a person takes all out, top first: all but the exchanges that an agent is at work on. So no
    /// agent changes the code out of sight.
    pub fn all_but_those_at_work(&self) -> Vec<BlockNumber> {
        let heads = self.heads();
        let at_work = self.blocks().filter(|block| is_at_work(block));
        let at_work: BTreeSet<BlockNumber> = at_work.map(Block::number).collect();
        let go = self
            .blocks()
            .filter(|block| !at_work.contains(&heads.of(block)));
        go.map(Block::number).collect()
    }

    /// The document with its block `number` as the last one of the exchange of `head`, a question or a task that is shown.
    pub fn with_it_last_in(self, number: BlockNumber, head: BlockNumber) -> Document {
        let mut others = self.exchange_of(head).into_iter();
        let last = others.rfind(|other| *other != number);
        let mut blocks = self.blocks.clone();
        let Some(at) = blocks.iter().position(|block| block.number() == number) else {
            return self;
        };
        let it = blocks.remove(at);
        let last = blocks
            .iter()
            .rposition(|block| Some(block.number()) == last);
        blocks.insert(last.map_or(at, |last| last + 1), it);
        self.with_order(blocks)
    }

    pub(super) fn heads(&self) -> Heads {
        Heads::among(&self.blocks)
    }
}

/// The blocks with each exchange in one piece: the question or the task, behind it the answer, and then the code, each in the
/// order that they had. What stood in between comes behind all of it. Blocks that are away follow the same rule.
///
/// ```text
/// 1  question           1  question
/// 2  text         ->    3  answer of 1
/// 3  answer of 1        2  text
/// ```
///
/// A block whose question is not in the document stays where it is. So does one that is of a block which asks for nothing:
/// no core makes one, and no block is lost by it.
fn in_one_piece(blocks: Vec<Block>) -> Vec<Block> {
    let heads = Heads::among(&blocks);
    let of_a_head = |block: &Block| heads.above(block).is_some();
    let (behind, others): (Vec<Block>, Vec<Block>) = blocks.into_iter().partition(of_a_head);
    if behind.is_empty() {
        return others;
    }
    let mut behind = by_their_heads(&heads, behind);
    let in_order = others.into_iter().flat_map(|block| {
        let its_own = behind.remove(&block.number()).unwrap_or_default();
        std::iter::once(block).chain(its_own)
    });
    in_order.collect()
}

/// The blocks that are of each question or task, the answers first.
fn by_their_heads(heads: &Heads, blocks: Vec<Block>) -> BTreeMap<BlockNumber, Vec<Block>> {
    let is_an_answer = |block: &Block| {
        let role = block.role();
        role.is_some_and(|role| matches!(role.kind, RoleKind::Answer { .. }))
    };
    let (answers, code): (Vec<Block>, Vec<Block>) = blocks.into_iter().partition(is_an_answer);
    let mut by_head: BTreeMap<BlockNumber, Vec<Block>> = BTreeMap::new();
    for block in answers.into_iter().chain(code) {
        by_head.entry(heads.of(&block)).or_default().push(block);
    }
    by_head
}

fn is_at_work(block: &Block) -> bool {
    let asking = block.role().and_then(|role| role.kind.asking());
    asking.is_some_and(|asking| matches!(asking.state, AskingState::AtWork { .. }))
}
