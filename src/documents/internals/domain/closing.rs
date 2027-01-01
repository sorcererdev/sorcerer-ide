//! A block is closed to its header, or open: who is told of that, and what opens one.

use std::collections::BTreeSet;

use super::block::{Block, BlockNumber};
use super::document::Document;

/// Whether the text of a block is in sight. It is a fact on the block and no step of the history, as it changes nothing but
/// what is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shut {
    #[default]
    Open,
    /// Only its header is shown. The block is in every list all the same, with its text: it is saved, an agent is told of it,
    /// and a window that opens it waits for nothing.
    Closed,
}

/// What a list says of a block, but for its text and how far it is. A window is given a block in full once one of these is
/// another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AsListed {
    number: BlockNumber,
    of: Option<BlockNumber>,
    shut: Shut,
}

impl Document {
    /// The document with its block `number`, shown or away, closed or open.
    pub fn with_shut(self, number: BlockNumber, shut: Shut) -> Document {
        self.with_block_changed(number, |block| block.with_shut(shut))
    }

    /// Those of `blocks` that are shown and closed, each once.
    pub(super) fn closed_among(&self, blocks: &[BlockNumber]) -> Vec<BlockNumber> {
        let closed = self.blocks().filter(|block| block.shut() == Shut::Closed);
        let closed = closed.map(Block::number);
        closed.filter(|number| blocks.contains(number)).collect()
    }

    /// The blocks that the list of `before` did not have, or had closed, open or of another block, top first. A window that
    /// had that list is given them in full.
    pub fn told_anew_since(&self, before: &[AsListed]) -> Vec<BlockNumber> {
        let before: BTreeSet<&AsListed> = before.iter().collect();
        let now = self.as_listed().into_iter();
        now.filter(|block| !before.contains(block))
            .map(|block| block.number)
            .collect()
    }

    /// The blocks that are shown, top first, with what the list says of each.
    pub fn as_listed(&self) -> Vec<AsListed> {
        let listed = self.blocks().map(|block| AsListed {
            number: block.number(),
            of: block.role().and_then(|role| role.kind.of()),
            shut: block.shut(),
        });
        listed.collect()
    }
}
