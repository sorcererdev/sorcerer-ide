//! A document: a named, ordered list of blocks, and where a new block goes in it.

use std::iter;

use crate::workspace::{ChangeMade, FilePath, FileText, Refusal, WholeLines};

use super::block::{Block, BlockNow, BlockNumber};
use super::block_change::BlockChange;
use super::document_name::DocumentName;
use super::refusal::DocumentsRefusal;

/// Where a new block goes in a document: above every block, or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Top,
    Bottom,
}

/// A document as `open_document` and `document_text` give it: its name and its blocks as they
/// are now, top first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentNow {
    pub name: DocumentName,
    pub blocks: Vec<BlockNow>,
}

/// A document's blocks in order, top first, and the number its next block gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    blocks: Vec<Block>,
    next_number: BlockNumber,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            blocks: Vec::new(),
            next_number: BlockNumber::FIRST,
        }
    }
}

impl Document {
    /// The blocks, top first.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// `Ok` unless a block of `file` is behind it or cannot read it, given what the workspace
    /// answered for the file's text: then refused as `BlockBehind`, naming the first such block
    /// from the top. A new block of `file` cannot be checked against one whose lines are not
    /// known now.
    pub fn caught_up_with(
        &self,
        file: &FilePath,
        text: &Result<FileText, Refusal>,
    ) -> Result<(), DocumentsRefusal> {
        self.blocks
            .iter()
            .filter(|block| block.file() == file)
            .try_for_each(|block| block.caught_up(text))
    }

    /// The document with a block of `file` over the lines `measured` at `place`, and that
    /// block, which takes the next number. Refused when the block would overlap one already
    /// there, or when one of the same file is behind (see `Block::apart_from`).
    ///
    /// Adding `now` at the top, `at` at the bottom and then a whole file at the top gives the
    /// blocks 3, 1 and 2, in that order.
    pub fn with_block(
        &self,
        file: FilePath,
        measured: WholeLines,
        place: Place,
    ) -> Result<(Document, Block), DocumentsRefusal> {
        let block = Block::new(self.next_number, file, measured);
        self.blocks
            .iter()
            .try_for_each(|held| held.apart_from(&block))?;
        Ok((self.with_placed(block.clone(), place), block))
    }

    /// Whether a block of the document is of `file`.
    pub fn has_a_block_of(&self, file: &FilePath) -> bool {
        self.blocks.iter().any(|block| block.file() == file)
    }

    /// The document once `change` to `file` is announced, with each block of that file taken through
    /// it (see `Block::follow`), and what is to be told of the blocks, top first.
    ///
    /// With `at` renamed, a document with the blocks `at` and `now` gives two: one with the edit
    /// inside `at`, and one with none inside `now`.
    pub fn follow(&self, file: &FilePath, change: &ChangeMade) -> (Document, Vec<BlockChange>) {
        let followed = self.blocks.iter().map(|block| {
            if block.file() == file {
                block.follow(change)
            } else {
                (block.clone(), None)
            }
        });
        let (blocks, told): (Vec<Block>, Vec<Option<BlockChange>>) = followed.unzip();
        let document = Document {
            blocks,
            next_number: self.next_number,
        };
        (document, told.into_iter().flatten().collect())
    }

    fn with_placed(&self, block: Block, place: Place) -> Document {
        let held = self.blocks.iter().cloned();
        let blocks = match place {
            Place::Top => iter::once(block).chain(held).collect(),
            Place::Bottom => held.chain(iter::once(block)).collect(),
        };
        Document {
            blocks,
            next_number: self.next_number.next(),
        }
    }
}
