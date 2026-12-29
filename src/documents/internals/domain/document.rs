//! A document: a named, ordered list of blocks, where a new block goes in it, and the groups of
//! what was typed in it.

use std::collections::VecDeque;
use std::iter;
use std::sync::Arc;

use crate::kernel::hash::Version;

use crate::workspace::{ChangeMade, FilePath, LastChange, WholeLines};

use super::block::{Block, BlockNow, BlockNumber};
use super::block_change::BlockChange;
use super::block_text_edit::BlockTextEdit;
use super::document_name::DocumentName;
use super::finding::FindingNumber;
use super::groups::Groups;
use super::list_number::ListNumber;
use super::own_changes::{BlockBytes, EditOfABlock};
use super::refusal::DocumentsRefusal;
use super::stretch::TypedIn;
/// How many blocks that a finding took out a document remembers.
pub(super) const KEPT_GONE: usize = 64;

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
    /// The number of the list when the document was read (see [`ListNumber`]).
    pub list: ListNumber,
    pub blocks: Vec<BlockNow>,
}

/// A document's blocks in order, top first, the number its next block gets, and the groups of what
/// was typed in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// How often the list of blocks was told of. Only `HeldDocuments` moves it on, as it puts an event in
    /// line. It is not kept between two runs of the core.
    pub(super) list: ListNumber,
    pub(super) blocks: Vec<Block>,
    /// Every block's number, so that of two blocks of one file the one higher up in the file comes
    /// first. Where a block is shown says nothing of that.
    ///
    /// The order is taken from the bytes when a block is added and when the nodes of its file's blocks
    /// are found. Until the next finding it holds: blocks never overlap, and following a change moves none
    /// past another. The bytes would not do meanwhile, as two blocks that touch and were emptied are both
    /// at the one byte.
    pub(super) down_the_files: Vec<BlockNumber>,
    pub(super) groups: Groups,
    pub(super) next_number: BlockNumber,
    /// How many findings there were that moved an edge, made a block or took one out.
    pub(super) findings: FindingNumber,
    /// The blocks that a finding took out, each as it was then, the last one at the end, at most
    /// [`KEPT_GONE`]. A key that was pressed before may still name one, and what it went through leads to the
    /// block that has its bytes now. They are in no list and in no reading.
    pub(super) gone: VecDeque<Arc<Gone>>,
}

/// A block that a finding took out, as it was then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Gone {
    pub block: Block,
    /// The block that was just above it in its file. It may have gone too.
    pub above: Option<BlockNumber>,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            list: ListNumber::default(),
            blocks: Vec::new(),
            down_the_files: Vec::new(),
            groups: Groups::default(),
            next_number: BlockNumber::FIRST,
            findings: FindingNumber::default(),
            gone: VecDeque::new(),
        }
    }
}

impl Document {
    /// The blocks, top first.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The number of each block, top first.
    pub fn order(&self) -> Vec<BlockNumber> {
        self.blocks.iter().map(Block::number).collect()
    }

    /// The block of that number, or the refusal `NoSuchBlock`.
    pub fn block(&self, number: BlockNumber) -> Result<&Block, DocumentsRefusal> {
        self.blocks
            .iter()
            .find(|block| block.number() == number)
            .ok_or(DocumentsRefusal::NoSuchBlock { block: number })
    }

    /// The same, or the one of that number that a finding took out, as it was then. Only the last
    /// [`KEPT_GONE`] of those are known.
    pub fn block_or_one_that_went(&self, number: BlockNumber) -> Result<&Block, DocumentsRefusal> {
        let mut gone = self.gone.iter().map(|gone| &gone.block);
        self.block(number)
            .or_else(|refusal| gone.find(|block| block.number() == number).ok_or(refusal))
    }

    /// How often the document's list was told of.
    pub fn list(&self) -> ListNumber {
        self.list
    }

    /// The groups of what was typed in the document.
    pub fn groups(&self) -> &Groups {
        &self.groups
    }

    /// The document with what `change` makes of its groups.
    pub fn with_groups(self, change: impl FnOnce(Groups) -> Groups) -> Document {
        Document {
            groups: change(self.groups),
            ..self
        }
    }

    /// The document with a block of `file` over the lines `measured` at `place`, and that
    /// block, which takes the next number. Refused when the block would overlap one already
    /// there (see `Block::apart_from`), which judges each by the text it has followed the file to.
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

    /// The first block, top first, that a block over the lines `measured` of `file` would overlap, as
    /// `with_block` judges it, or `None` when such a block could be added.
    pub fn block_in_the_way_of(
        &self,
        file: &FilePath,
        measured: &WholeLines,
    ) -> Option<BlockNumber> {
        let new = Block::new(self.next_number, file.clone(), measured.clone());
        let mut held = self.blocks.iter();
        let in_the_way = held.find(|held| held.apart_from(&new).is_err());
        in_the_way.map(Block::number)
    }

    /// The document without the block `number`, which a person took out. Unlike one that a finding took
    /// out it is not remembered, so a key that names it is refused. Its number is not used again.
    pub fn without_block(&self, number: BlockNumber) -> Document {
        let mut without = self.clone();
        without.blocks.retain(|block| block.number() != number);
        without.down_the_files.retain(|held| *held != number);
        without
    }

    /// Whether a block of the document is of `file`.
    pub fn has_a_block_of(&self, file: &FilePath) -> bool {
        self.blocks_of(file).next().is_some()
    }

    /// The blocks of `file`, in the document's order, top first.
    pub(super) fn blocks_of<'a>(&'a self, file: &'a FilePath) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |block| block.file() == file)
    }

    /// The bytes that each block of `file` has in its text of `version`, from the top of the file down. A
    /// block that is not there now is left out.
    pub(super) fn bytes_of_blocks(&self, file: &FilePath, version: Version) -> Vec<BlockBytes> {
        let down_the_file = self
            .down_the_files
            .iter()
            .filter_map(|number| self.block(*number).ok())
            .filter(|block| block.file() == file);
        let held = down_the_file.filter_map(|block| {
            Some(BlockBytes {
                block: block.number(),
                bytes: block.bytes_at(version)?,
            })
        });
        held.collect()
    }

    /// Where the block is among all the blocks down the files, from 0.
    pub(super) fn place_down_the_files(&self, block: BlockNumber) -> Option<usize> {
        place_of(block, &self.down_the_files)
    }

    /// The block just above `block` in its file. One of another file says nothing: a finding there moves it
    /// down the order.
    pub(super) fn block_above_in_its_file(&self, block: &Block) -> Option<BlockNumber> {
        let place = self.place_down_the_files(block.number())?;
        let mut above = self.down_the_files[..place].iter().rev().copied();
        above.find(|number| {
            self.block(*number)
                .is_ok_and(|above| above.file() == block.file())
        })
    }

    /// The place of a block among all of them and those that went, to sort by. One that went comes right after
    /// the block that it was below, and before the next: with blocks 1 and 3 there, 2 is between them. Of two
    /// that went from below the same block the one that went first is higher.
    pub(super) fn place_with_those_gone(&self, block: BlockNumber) -> Vec<usize> {
        if let Some(place) = self.place_down_the_files(block) {
            return vec![place + 1];
        }
        let mut gone = self.gone.iter().enumerate();
        // The 0 is above every block there is.
        let Some((which, gone)) = gone.find(|(_, gone)| gone.block.number() == block) else {
            return vec![0];
        };
        let above = gone.above.map(|above| self.place_with_those_gone(above));
        [above.unwrap_or_else(|| vec![0]), vec![which]].concat()
    }

    /// The document with what `change` makes of each block of `file`.
    pub(super) fn with_blocks_of(
        self,
        file: &FilePath,
        change: impl Fn(Block) -> Block,
    ) -> Document {
        let (document, _) = self.with_each_block_of(file, |block| (change(block), None));
        document
    }

    /// The document once `change` to `file` is announced, with each block of that file taken through
    /// it (see `Block::follow`), and what is to be told of the blocks, top first.
    ///
    /// With `at` renamed, a document with the blocks `at` and `now` gives two: one with the edit
    /// inside `at`, and one with none inside `now`.
    pub fn follow(&self, file: &FilePath, change: &ChangeMade) -> (Document, Vec<BlockChange>) {
        self.clone()
            .with_each_block_of(file, |block| block.follow(change))
    }

    /// The document with each block of `file` that has not passed `change` taken through it, ahead of
    /// its announcement (see `Block::through`), and what it did to those, top first.
    ///
    /// `edits` are the edits of the change with the blocks they were typed in, or none for somebody
    /// else's change.
    pub fn through(
        self,
        file: &FilePath,
        change: &ChangeMade,
        edits: &[EditOfABlock],
    ) -> (Document, Vec<BlockChange>) {
        let down_the_files = self.down_the_files.clone();
        self.with_each_block_of(file, |block| {
            let typed_in: Vec<TypedIn> = edits
                .iter()
                .map(|edit| typed_in_as_seen_by(block.number(), edit.block, &down_the_files))
                .collect();
            block.through(change, &typed_in)
        })
    }

    /// The document with every change that its blocks have followed counted as told (see
    /// `Block::with_all_told`).
    pub fn with_all_told(self) -> Document {
        let blocks = self.blocks.into_iter().map(Block::with_all_told).collect();
        Document { blocks, ..self }
    }

    /// The document with `moved` put in place of each block of `file`, and what it gave of them.
    fn with_each_block_of(
        self,
        file: &FilePath,
        moved: impl Fn(Block) -> (Block, Option<BlockChange>),
    ) -> (Document, Vec<BlockChange>) {
        let blocks = self.blocks.into_iter().map(|block| {
            if block.file() == file {
                moved(block)
            } else {
                (block, None)
            }
        });
        let (blocks, changes): (Vec<Block>, Vec<Option<BlockChange>>) = blocks.unzip();
        let document = Document { blocks, ..self };
        (document, changes.into_iter().flatten().collect())
    }

    /// The last change to `file` that every block of it has followed: none yet when one has followed
    /// none.
    pub fn last_change_followed(&self, file: &FilePath) -> LastChange {
        let followed = self.blocks_of(file).map(Block::last_change);
        followed.min().unwrap_or_default()
    }

    /// What the changes to `file` did to its blocks, after the version that those of `edits` in the
    /// file name and as far as the blocks have followed: oldest first, and for each change top first.
    /// Those that were followed or told long ago are among them.
    ///
    /// A stretch remembers the changes it went through. A whole file does not, so for that `since` has
    /// the changes to the file after that version.
    pub fn changes_since(
        &self,
        file: &FilePath,
        edits: &[BlockTextEdit],
        since: &[ChangeMade],
    ) -> Vec<BlockChange> {
        let typed_in = edits.iter().find_map(|edit| {
            let block = self.block_or_one_that_went(edit.block).ok()?;
            (block.file() == file).then_some((block, edit))
        });
        let Some((block, edit)) = typed_in else {
            return Vec::new();
        };
        let followed = since
            .iter()
            .filter(|change| block.last_change().holds(change.number));
        let of_the_whole_file = followed.filter_map(|change| block.whole_file_through(change));
        let last_had = block
            .knows_the_text_of(edit)
            .then_some(edit.last_change)
            .into_iter();
        let of_the_stretches = last_had.flat_map(|last| {
            let blocks = self.blocks_of(file);
            blocks.flat_map(move |block| block.changes_after(last).cloned())
        });
        let mut changes: Vec<BlockChange> = of_the_whole_file.chain(of_the_stretches).collect();
        changes.sort_by_key(|change| change.number);
        changes
    }

    fn with_placed(&self, block: Block, place: Place) -> Document {
        let down_the_files = self.down_the_files_with(&block);
        let held = self.blocks.iter().cloned();
        let blocks = match place {
            Place::Top => iter::once(block).chain(held).collect(),
            Place::Bottom => held.chain(iter::once(block)).collect(),
        };
        Document {
            blocks,
            down_the_files,
            next_number: self.next_number.next(),
            ..self.clone()
        }
    }

    /// The order down the files with `new` in it: just after the lowest block that is above it in its
    /// file, or before all when none is.
    fn down_the_files_with(&self, new: &Block) -> Vec<BlockNumber> {
        let is_above = |number: &BlockNumber| {
            let mut above = self.blocks.iter().filter(|held| held.is_above(new));
            above.any(|held| held.number() == *number)
        };
        let lowest_above = self.down_the_files.iter().rposition(is_above);
        let mut order = self.down_the_files.clone();
        order.insert(lowest_above.map_or(0, |at| at + 1), new.number());
        order
    }
}

/// Where the block `typed_in` is, as `block` of the same file sees it.
fn typed_in_as_seen_by(
    block: BlockNumber,
    typed_in: Option<BlockNumber>,
    down_the_files: &[BlockNumber],
) -> TypedIn {
    match typed_in {
        Some(typed_in) if typed_in == block => TypedIn::ThisStretch,
        Some(typed_in) if place_of(typed_in, down_the_files) < place_of(block, down_the_files) => {
            TypedIn::AStretchAbove
        }
        _ => TypedIn::Elsewhere,
    }
}

fn place_of(block: BlockNumber, down_the_files: &[BlockNumber]) -> Option<usize> {
    down_the_files.iter().position(|number| *number == block)
}
