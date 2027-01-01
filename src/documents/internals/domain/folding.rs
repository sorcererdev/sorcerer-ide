//! What is under a block is folded away: which blocks are in sight, and what has one in sight again.

use std::collections::BTreeSet;

use crate::workspace::FilePath;

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::runs::depth_given;

/// Whether what is under a block is in sight. It is a fact on the block and no step of the history, as it changes nothing but
/// what is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fold {
    #[default]
    Open,
    /// All that is under the block is folded away. It is in the document all the same: it is saved, and an agent is told
    /// of it. Only the list that a window gets is without it.
    Folded,
}

/// What a list says of a block that is in sight, but for its text. A window is given a block in full once one of these is
/// another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AsListed {
    number: BlockNumber,
    depth: usize,
    fold: Fold,
}

impl Document {
    /// The blocks that a window gets, top first: the shown ones, but for all that is under a folded one.
    ///
    /// In `a(b(c) d) e` with `b` folded they are `a`, `b`, `d` and `e`. With `a` folded too they are `a` and `e`, and `b` is
    /// folded still once `a` is open.
    pub fn in_sight(&self) -> impl Iterator<Item = &Block> {
        let nesting = self.nesting();
        let shown = self.blocks().enumerate();
        let in_sight = shown.scan(0, move |folded_up_to, (index, block)| {
            let is_in_sight = index >= *folded_up_to;
            if is_in_sight && block.fold() == Fold::Folded {
                *folded_up_to = nesting.run_of(index).end;
            }
            Some(is_in_sight.then_some(block))
        });
        in_sight.flatten()
    }

    /// The document with `fold` on its block `number`, shown or away.
    pub fn with_fold(self, number: BlockNumber, fold: Fold) -> Document {
        self.with_block_changed(number, |block| block.with_fold(fold))
    }

    /// The document with each block open that one of `blocks` is folded away under. What those blocks have folded themselves
    /// stays so.
    pub fn with_in_sight(self, blocks: &[BlockNumber]) -> Document {
        let folded = self.folded_over(blocks);
        folded.into_iter().fold(self, |document, number| {
            document.with_fold(number, Fold::Open)
        })
    }

    fn folded_over(&self, blocks: &[BlockNumber]) -> Vec<BlockNumber> {
        let shown: Vec<&Block> = self.blocks().collect();
        let nesting = self.nesting();
        let has_one_under_it = |index: usize| {
            let mut under = nesting.run_of(index).skip(1);
            under.any(|under| blocks.contains(&shown[under].number()))
        };
        let folded = shown.iter().enumerate();
        folded
            .filter(|(index, block)| block.fold() == Fold::Folded && has_one_under_it(*index))
            .map(|(_, block)| block.number())
            .collect()
    }

    /// Those of `blocks` that are under no other of them. Of a run it is the first one.
    pub(super) fn topmost_of(&self, blocks: &[BlockNumber]) -> Vec<BlockNumber> {
        let runs = blocks.iter().map(|block| self.run_of(*block));
        let under: BTreeSet<BlockNumber> = runs.flat_map(|run| run.into_iter().skip(1)).collect();
        let topmost = blocks.iter().filter(|block| !under.contains(block));
        topmost.copied().collect()
    }

    /// The blocks in sight that the list of `before` did not have, or had at another depth or with another fold, top first.
    /// A window that had that list is given
    /// them in full.
    pub fn told_anew_since(&self, before: &[AsListed]) -> Vec<BlockNumber> {
        let before: BTreeSet<&AsListed> = before.iter().collect();
        let now = self.as_listed().into_iter();
        now.filter(|block| !before.contains(block))
            .map(|block| block.number)
            .collect()
    }

    /// The blocks that are in sight, top first, with what the list says of each.
    pub fn as_listed(&self) -> Vec<AsListed> {
        let in_sight = self.in_sight();
        in_sight
            .map(|block| AsListed {
                number: block.number(),
                depth: depth_given(block),
                fold: block.fold(),
            })
            .collect()
    }

    /// The files of the shown blocks that are folded or folded away: a turn that opens a fold tells of any of them.
    pub(super) fn files_of_each_fold(&self) -> BTreeSet<FilePath> {
        let in_sight = self.in_sight();
        let open: BTreeSet<BlockNumber> = in_sight
            .filter(|block| block.fold() == Fold::Open)
            .map(Block::number)
            .collect();
        let of_a_fold = self
            .blocks()
            .filter(|block| !open.contains(&block.number()));
        of_a_fold.map(|block| block.file().clone()).collect()
    }
}
