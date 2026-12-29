//! A document as it is kept between two runs of the core: its blocks without their texts, each with what
//! its node is found again by.

use std::collections::BTreeSet;

use crate::workspace::{FilePath, NodeMark};

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::document_name::DocumentName;

/// A document as it is kept. The groups of what was typed are not: an undo ends with the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptDocument {
    pub name: DocumentName,
    /// The number that the next new block gets. It is kept because the numbers of blocks that went are not
    /// used again: with block 2 removed from `[1, 2]` it is 3.
    pub next_number: BlockNumber,
    /// The blocks in the document's order, top first, lost ones too.
    pub blocks: Vec<KeptBlock>,
}

/// A block as it is kept.
///
/// The block of `now` in version A of `fixed_clock.rs` is number 1, lines 35 to 37, with the mark of a
/// `function_item` that begins `fn now(&self) -> SystemTime {` and has the hash `76887934`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBlock {
    pub number: BlockNumber,
    pub file: FilePath,
    /// The first and the last line, as last known when the documents were written. They are for a person to
    /// see while the block is lost. The node is found by its mark alone.
    pub lines: (usize, usize),
    pub mark: NodeMark,
}

/// Whether `now` says something that `last`, which was last written, does not: another list, or another
/// label, hash, rank or next number.
///
/// Other lines alone do not count, as each line typed above a block gives it others. Nor does the empty
/// document `main` that every core starts with: a store without it says the same.
pub fn is_worth_a_write(last: &[KeptDocument], now: &[KeptDocument]) -> bool {
    let said = |documents: &[KeptDocument]| -> Vec<KeptDocument> {
        let said = documents.iter().filter(|it| !it.is_as_a_core_starts());
        said.map(KeptDocument::without_lines).collect()
    };
    said(last) != said(now)
}

impl KeptDocument {
    /// `document`, whose name is `name`, as it is to be kept.
    pub fn of(name: &DocumentName, document: &Document) -> KeptDocument {
        KeptDocument {
            name: name.clone(),
            next_number: document.next_number,
            blocks: document.blocks().iter().map(KeptBlock::of).collect(),
        }
    }

    /// The document that was kept, each block of it lost until its node is looked for.
    pub fn restored(self) -> Document {
        let blocks: Vec<Block> = self.blocks.into_iter().map(KeptBlock::restored).collect();
        Document {
            down_the_files: blocks.iter().map(Block::number).collect(),
            blocks,
            next_number: self.next_number,
            ..Document::default()
        }
    }

    /// Whether each number names one block, and the next one none yet. Were it not so, a block added later
    /// could have the number of another.
    pub fn uses_each_number_once(&self) -> bool {
        let numbers: BTreeSet<BlockNumber> = self.blocks.iter().map(|block| block.number).collect();
        let is_free = numbers.last().is_none_or(|last| *last < self.next_number);
        numbers.len() == self.blocks.len() && is_free
    }

    fn is_as_a_core_starts(&self) -> bool {
        self.name == DocumentName::main()
            && self.blocks.is_empty()
            && self.next_number == BlockNumber::FIRST
    }

    fn without_lines(&self) -> KeptDocument {
        let blocks = self.blocks.iter().map(|block| KeptBlock {
            lines: (0, 0),
            ..block.clone()
        });
        KeptDocument {
            blocks: blocks.collect(),
            ..self.clone()
        }
    }
}

impl KeptBlock {
    fn of(block: &Block) -> KeptBlock {
        KeptBlock {
            number: block.number(),
            file: block.file().clone(),
            lines: block.lines(),
            mark: block.mark().clone(),
        }
    }

    fn restored(self) -> Block {
        Block::not_looked_for_yet(self.number, self.file, self.lines, self.mark)
    }
}
