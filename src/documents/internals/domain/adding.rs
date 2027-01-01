//! What becomes of a document when lines of a file are added to it: a new block, or none where a block shows them
//! already.

use crate::kernel::hash::Version;
use crate::kernel::hex_start::HexStart;
use crate::workspace::{FilePath, FileText, WholeLines};

use super::block::{Block, BlockNumber};
use super::document::{Document, Place};
use super::refusal::DocumentsRefusal;
use super::role::Role;
use super::runs::depth_given;

/// A place in one text of a file: the byte 1,028 of the version `5613ed51` is the `s` of `self.time`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteInFile {
    pub version: HexStart,
    pub byte: usize,
}

/// What adding some lines gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed {
    /// The document with this new block.
    New(Box<Document>, BlockNumber),
    /// This block shows all of the lines already, so the document is as it was.
    ShownAlready(BlockNumber),
}

/// What becomes of the shown blocks that are inside lines which are added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlocksInside {
    /// They go away for the new block, as a person asks who opens a whole file.
    GoAway,
    /// The lines are refused. An agent takes nothing away that a person sees.
    AreInTheWay,
}

impl Document {
    /// The lines `measured` of `file`, whose text is `text`, added at `place`. The blocks of the file have been followed to
    /// that text.
    ///
    /// - A shown block that has every byte of the lines shows them already: nothing is added.
    /// - Otherwise each shown block that shares a byte with them has to be all inside them. Those go away, and the new block
    ///   stands where the first of them stood, whatever `place` says.
    /// - Where one is only partly inside, the lines are refused as `BlockOverlaps`. So they are where `blocks_inside` are in
    ///   the way.
    ///
    /// With `at` as block 2 and `now` as block 3, the `impl` around `now` takes the place of block 3, and adding `now`
    /// again gives that `impl`. A block that goes is away: it follows its file on, so that an older undo still finds its
    /// text. That it went is in no group, as adding is not in the history. The new block stands for it, so
    /// `with_those_it_stands_for` can show it again.
    pub fn with_block(
        &self,
        file: FilePath,
        measured: WholeLines,
        text: &FileText,
        place: Place,
        blocks_inside: BlocksInside,
    ) -> Result<Placed, DocumentsRefusal> {
        let block = Block::new(self.next_number, file, measured);
        if let Some(shows_it) = self.block_that_shows(&block) {
            return Ok(Placed::ShownAlready(shows_it));
        }
        let inside = match blocks_inside {
            BlocksInside::GoAway => self.those_inside(&block)?,
            BlocksInside::AreInTheWay => self.nothing_in_the_way_of(&block)?,
        };
        let index = match inside.first() {
            Some(first) => self.index_of(*first)?,
            None => self.index_for(place)?,
        };
        let without = inside.iter().fold(self.clone(), |document, number| {
            document.with_block_away(*number, Some(text))
        });
        let number = block.number();
        let block = block
            .standing_for(&inside)
            .with_role(self.first_role_of(&inside));
        let document = without.with_placed(block, index);
        Ok(Placed::New(Box::new(document), number))
    }

    /// The role of the first of `blocks` that has one. A block that takes the place of others has it: the whole file that is
    /// opened from a function below a task is below that task too.
    fn first_role_of(&self, blocks: &[BlockNumber]) -> Option<Role> {
        let mut blocks = blocks.iter().filter_map(|number| self.block(*number).ok());
        blocks.find_map(Block::role).cloned()
    }

    /// No block at all, where no shown one shares a byte with `block`. Else it is refused as `BlockOverlaps`, naming the
    /// first that does.
    fn nothing_in_the_way_of(&self, block: &Block) -> Result<Vec<BlockNumber>, DocumentsRefusal> {
        let mut shown = self.blocks_of(block.file());
        shown.try_for_each(|shown| shown.apart_from(block))?;
        Ok(Vec::new())
    }

    /// The shown blocks that share a byte with `block`, top first, where each is all inside it. Refused as `BlockOverlaps`
    /// where one is not, naming the first of those.
    ///
    /// The `impl` around `now` has the block of `now` inside. The other way round it is refused, as the `impl` shows more
    /// than `now`. So is a section while a shown paragraph of it has gone on with a line below the section: that line would
    /// be shown nowhere.
    pub(super) fn those_inside(&self, block: &Block) -> Result<Vec<BlockNumber>, DocumentsRefusal> {
        let mut shown = self.blocks_of(block.file());
        shown.try_fold(Vec::new(), |mut inside, shown| {
            if let Err(overlaps) = shown.apart_from(block) {
                if !block.holds_more_than(shown) {
                    return Err(overlaps);
                }
                inside.push(shown.number());
            }
            Ok(inside)
        })
    }

    /// The first shown block of `file` that has the byte `byte` of the text of `version`. The blocks of the file have been
    /// followed to that text.
    ///
    /// With `now` shown, the byte 1,028 of version A, which is the `s` of `self.time`, is in its block.
    pub fn block_with_the_byte(
        &self,
        file: &FilePath,
        version: Version,
        byte: usize,
    ) -> Option<BlockNumber> {
        let mut shown = self.blocks_of(file);
        let has_it = shown.find(|shown| shown.has_byte(version, byte));
        has_it.map(Block::number)
    }

    /// The first shown block that has every byte of `block`.
    fn block_that_shows(&self, block: &Block) -> Option<BlockNumber> {
        let mut shown = self.blocks_of(block.file());
        let shows_it =
            shown.find(|shown| shown.apart_from(block).is_err() && shown.holds_all_of(block));
        shows_it.map(Block::number)
    }

    /// The index that a block at `place` gets, among those that are shown and away.
    fn index_for(&self, place: Place) -> Result<usize, DocumentsRefusal> {
        match place {
            Place::Top => Ok(0),
            Place::Bottom => Ok(self.blocks.len()),
            Place::Below(above) => Ok(self.index_of(above)? + 1),
            Place::LastUnder(above) | Place::Behind(above) => {
                self.index_below_the_run_of(above, place)
            }
        }
    }

    /// The index right below all that is under the shown block `above`, for a block that is made at `place`.
    ///
    /// The away blocks there that are deeper than the new one go before it. They come back under what is above them, and
    /// not under the new one. An away block among the shown ones of the run says nothing of where that ends.
    fn index_below_the_run_of(
        &self,
        above: BlockNumber,
        place: Place,
    ) -> Result<usize, DocumentsRefusal> {
        let last = self.run_of(above).last().copied().unwrap_or(above);
        let below = self.index_of(last)? + 1;
        let depth = self.depth_at(place).unwrap_or_default();
        let deeper = self.blocks[below..].iter();
        let deeper = deeper.take_while(|block| !block.is_shown() && depth_given(block) > depth);
        Ok(below + deeper.count())
    }

    /// How deep a block with a role is that is made at `place`. `None` where the place says nothing of that.
    pub fn depth_at(&self, place: Place) -> Option<usize> {
        let (above, deeper) = match place {
            Place::Top | Place::Bottom | Place::Below(_) => return None,
            Place::LastUnder(above) => (above, 1),
            Place::Behind(above) => (above, 0),
        };
        let index = self.blocks().position(|shown| shown.number() == above)?;
        Some(self.nesting().depth(index) + deeper)
    }

    /// The index of a shown block. An away one is refused as `NoSuchBlock`.
    fn index_of(&self, number: BlockNumber) -> Result<usize, DocumentsRefusal> {
        let is_it = |block: &Block| block.is_shown() && block.number() == number;
        let index = self.blocks.iter().position(is_it);
        index.ok_or(DocumentsRefusal::NoSuchBlock { block: number })
    }
}
