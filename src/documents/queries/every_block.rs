//! The `every_block` query of the documents feature: the blocks of a document, shown and away, with no text.

use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::Role;
use crate::documents::main::Documents;
use crate::workspace::FilePath;

/// A block as the list has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockListed {
    pub number: BlockNumber,
    pub file: FilePath,
    /// `None` for a block of the code buffer.
    pub role: Option<Role>,
    pub is: ShownOrAway,
}

/// Whether a block is among those that a document shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownOrAway {
    Shown,
    /// It was taken out, and an undo may show it again.
    Away,
}

/// The `every_block` query: the blocks of the document `name` in its order, each one that is away at its place. No file is
/// read for it. A document that was never opened is refused as `NoSuchDocument`.
///
/// With block 2 of `[1, 2, 3]` taken out it gives the three, and 2 as away. Once a save has forgotten 2, as no undo can show
/// it any more, it gives 1 and 3.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn every_block(
    documents: &Documents,
    name: &DocumentName,
) -> Result<Vec<BlockListed>, DocumentsRefusal> {
    documents.held.read(name, |document| {
        Ok(document.shown_and_away().map(listed).collect())
    })
}

fn listed(block: &Block) -> BlockListed {
    BlockListed {
        number: block.number(),
        file: block.file().clone(),
        role: block.role().cloned(),
        is: if block.is_shown() {
            ShownOrAway::Shown
        } else {
            ShownOrAway::Away
        },
    }
}
