//! What is under a block: the run of the blocks behind it that are deeper.

use std::collections::BTreeSet;

use crate::kernel::nesting::Nesting;

use super::block::{Block, BlockNumber};
use super::document::Document;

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
