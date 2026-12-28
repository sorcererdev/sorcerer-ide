//! A document: a named, ordered list of blocks, where a new block goes in it, and the groups of
//! what was typed in it.

use std::collections::BTreeMap;
use std::iter;

use crate::workspace::{ChangeMade, FilePath, FileText, LastChange, Refusal, WholeLines};

use super::block::{Block, BlockNow, BlockNumber, TimeNamed};
use super::block_change::BlockChange;
use super::block_text_edit::{BlockTextEdit, EditInFile};
use super::document_name::DocumentName;
use super::groups::Groups;
use super::own_changes::EditOfABlock;
use super::refusal::DocumentsRefusal;
use super::stretch::TypedIn;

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

/// A document's blocks in order, top first, the number its next block gets, and the groups of what
/// was typed in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    blocks: Vec<Block>,
    /// Every block's number, so that of two blocks of one file the one higher up in the file comes
    /// first. Where a block is shown says nothing of that.
    ///
    /// The order is taken from the bytes when a block is added, and then it holds for good: blocks
    /// never overlap, and following a change moves none past another. The bytes would not do later
    /// on, as two blocks that touch and were emptied are both at the one byte.
    down_the_files: Vec<BlockNumber>,
    groups: Groups,
    next_number: BlockNumber,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            blocks: Vec::new(),
            down_the_files: Vec::new(),
            groups: Groups::default(),
            next_number: BlockNumber::FIRST,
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

    /// `Ok` unless a block of `file` is behind it or cannot read it, given what the workspace
    /// answered for the file's text: then refused as `BlockBehind`, naming the first such block
    /// from the top. A new block of `file` cannot be checked against one whose lines are not
    /// known now.
    pub fn caught_up_with(
        &self,
        file: &FilePath,
        text: &Result<FileText, Refusal>,
    ) -> Result<(), DocumentsRefusal> {
        self.blocks_of(file)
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
        self.blocks_of(file).next().is_some()
    }

    /// The numbers of the blocks of `file`, in the document's order, top first.
    pub fn numbers_of_blocks_of(&self, file: &FilePath) -> Vec<BlockNumber> {
        self.blocks_of(file).map(Block::number).collect()
    }

    fn blocks_of<'a>(&'a self, file: &'a FilePath) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |block| block.file() == file)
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

    /// `edits` as edits of the blocks' files (see `Block::in_the_file`), those of one file from the
    /// top of the file down, block by block.
    ///
    /// Those of one file name one version of it, and one time when it had that version more than once,
    /// or they are refused as `TextChanged`.
    ///
    /// Two texts put at one byte stay in the order they are sent in. So one typed at the end of a
    /// block lands above one typed at the start of the block that touches it, whichever a window
    /// sent first.
    pub fn in_the_files(
        &self,
        edits: &[BlockTextEdit],
    ) -> Result<Vec<EditInFile>, DocumentsRefusal> {
        self.one_time_of_each_file(edits)?;
        let mut down_the_files: Vec<&BlockTextEdit> = edits.iter().collect();
        down_the_files.sort_by_key(|edit| {
            let place = place_of(edit.block, &self.down_the_files);
            (place, edit.range.start, edit.range.end)
        });
        let in_the_files = down_the_files.into_iter().map(|edit| {
            Ok(EditInFile {
                block: edit.block,
                edit: self.block(edit.block)?.in_the_file(edit)?,
            })
        });
        in_the_files.collect()
    }

    /// `Ok` unless two of `edits` are measured in two texts of one file.
    fn one_time_of_each_file(&self, edits: &[BlockTextEdit]) -> Result<(), DocumentsRefusal> {
        let mut named: BTreeMap<&FilePath, TimeNamed> = BTreeMap::new();
        for edit in edits {
            let block = self.block(edit.block)?;
            let Some(time) = block.time_named(edit) else {
                continue;
            };
            if *named.entry(block.file()).or_insert(time) != time {
                let file = block.file().clone();
                return Err(Refusal::TextChanged { file }.into());
            }
        }
        Ok(())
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
            let block = self.block(edit.block).ok()?;
            (block.file() == file).then_some((block, edit))
        });
        let Some((block, edit)) = typed_in else {
            return Vec::new();
        };
        let followed = since
            .iter()
            .filter(|change| block.last_change().holds(change.number));
        let of_the_whole_file = followed.filter_map(|change| block.whole_file_through(change));
        let first = match block.time_named(edit) {
            Some(TimeNamed::Before(first)) => Some(first),
            Some(TimeNamed::Now) | None => None,
        };
        let of_the_stretches = first.into_iter().flat_map(|first| {
            let blocks = self.blocks_of(file);
            blocks.flat_map(move |block| block.changes_from(first).cloned())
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
            groups: self.groups.clone(),
            next_number: self.next_number.next(),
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
