//! The changes that one request on a document made to a file, and which block each text they put in
//! belongs to.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::workspace::{ChangeNumber, FilePath};

use super::block::BlockNumber;

use super::stretch::{TypedIn, through_edit};

/// The changes that one request on a document made to `file`, by their numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnChanges {
    pub file: FilePath,
    pub by_number: BTreeMap<ChangeNumber, WhoseText>,
}

/// Which block the texts that a change put in belong to. The bytes do not say it for a text put where
/// two blocks touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhoseText {
    /// The change was typed: its first edit in the first of these blocks, its second in the second,
    /// and so on.
    TypedIn(Vec<BlockNumber>),
    /// The change took another one back, and these are the bytes that the blocks of the file had before
    /// that one. What comes back goes into each block that had it: the one of them that is shown, and those
    /// that are away. When none is shown it goes into the shown block that is there now.
    BackTo {
        held: Vec<BlockBytes>,
        /// The blocks that the text was typed in at first.
        typed_in: BTreeSet<BlockNumber>,
    },
}

/// The bytes a block had in a text of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockBytes {
    pub block: BlockNumber,
    pub bytes: Range<usize>,
}

/// An edit of a file, and the blocks whose text it puts in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditOfABlock {
    pub edit: Edit,
    /// The shown block that the text goes into, or `None` when it goes into none.
    pub block: Option<BlockNumber>,
    /// Where a text that comes back lay, as each block saw it that had bytes then: in it, above it, or
    /// elsewhere. Blocks that are away go by this, as several of them may have had the text. Empty for a
    /// text that was typed.
    pub where_it_lay: BTreeMap<BlockNumber, TypedIn>,
}

impl OwnChanges {
    /// No change to `file`: every change to it is somebody else's.
    pub fn none(file: FilePath) -> OwnChanges {
        OwnChanges {
            file,
            by_number: BTreeMap::new(),
        }
    }
}

impl WhoseText {
    /// `edits`, those of the change, each with the block whose text it puts in. They do together
    /// what the change did. `blocks` are the shown ones of the file just before the change, down the file.
    ///
    /// Two blocks that touch, `986..1044` and `1044..1046`, both emptied by one change, get their
    /// text back as one edit of 60 bytes. It becomes two here, one of 58 bytes and one of 2.
    pub fn block_by_block(&self, edits: &[Edit], blocks: &[BlockBytes]) -> Vec<EditOfABlock> {
        match self {
            WhoseText::TypedIn(typed_in) => {
                let typed_in = typed_in.iter().copied().map(Some);
                let typed = edits.iter().cloned().zip(typed_in);
                typed
                    .map(|(edit, block)| EditOfABlock {
                        edit,
                        block,
                        where_it_lay: BTreeMap::new(),
                    })
                    .collect()
            }
            WhoseText::BackTo { held, .. } => back_in_blocks(held, edits, blocks),
        }
    }

    /// The blocks that a person typed the change in, or the first of the changes that this one takes back or makes
    /// again.
    pub fn typed_in(&self) -> BTreeSet<BlockNumber> {
        match self {
            WhoseText::TypedIn(typed_in) => typed_in.iter().copied().collect(),
            WhoseText::BackTo { typed_in, .. } => typed_in.clone(),
        }
    }
}

impl BlockBytes {
    /// Whether the block holds the byte `place` or ends just before it, so that a text put there can be in
    /// the block.
    pub fn reaches(&self, place: usize) -> bool {
        self.bytes.start <= place && place <= self.bytes.end
    }
}

/// `edits`, those of a change that took another back, each with the block that the text it brings goes into.
/// `blocks` are the shown ones of the file just before the change.
///
/// The pieces are put in one after another, and each finds the blocks as the ones before left them. A
/// blank line and `later` come back at the end of `now`, and the block that `later` had is gone: both
/// are then in the block of `now`.
fn back_in_blocks(held: &[BlockBytes], edits: &[Edit], blocks: &[BlockBytes]) -> Vec<EditOfABlock> {
    let pieces = edits.iter().flat_map(|edit| back_to(held, edit));
    let start = (blocks.to_vec(), Vec::new());
    let (_, in_blocks) = pieces.fold(start, |(blocks, mut in_blocks), piece| {
        let piece = piece.in_a_block_there(&blocks);
        let blocks = blocks_after(&blocks, &piece);
        in_blocks.push(piece);
        (blocks, in_blocks)
    });
    in_blocks
}

impl EditOfABlock {
    /// This with the shown block that its text goes into now: one that had it, while that one still reaches the
    /// place. Else the block above that ends there, so that a text which came after a block's last byte comes
    /// back to that block; else the one that holds the place or begins there. An edit that brings
    /// nothing back is no block's, and neither is one at a place that no block reaches.
    fn in_a_block_there(self, blocks: &[BlockBytes]) -> EditOfABlock {
        let Edit::Moved { at: place, .. } = self.edit else {
            return self;
        };
        let reaching: Vec<&BlockBytes> =
            blocks.iter().filter(|block| block.reaches(place)).collect();
        let had_it = reaching.iter().find(|held| self.lay_in(held.block));
        let ends_there = reaching.iter().find(|held| held.bytes.end == place);
        let goes_into = had_it.or(ends_there).or(reaching.first());
        EditOfABlock {
            block: goes_into.map(|held| held.block),
            ..self
        }
    }

    /// Whether the text that comes back lay in `block`.
    fn lay_in(&self, block: BlockNumber) -> bool {
        self.where_it_lay.get(&block) == Some(&TypedIn::ThisStretch)
    }
}

/// `blocks`, those of a file from its top down, after `edit`.
fn blocks_after(blocks: &[BlockBytes], edit: &EditOfABlock) -> Vec<BlockBytes> {
    let place_of = |block: BlockNumber| blocks.iter().position(|held| held.block == block);
    let typed_in = edit.block.and_then(place_of);
    let moved = blocks.iter().enumerate().map(|(place, held)| {
        let typed_in = match typed_in {
            Some(typed_in) if typed_in == place => TypedIn::ThisStretch,
            Some(typed_in) if typed_in < place => TypedIn::AStretchAbove,
            _ => TypedIn::Elsewhere,
        };
        let (bytes, _) = through_edit(&held.bytes, &edit.edit, typed_in);
        BlockBytes {
            block: held.block,
            bytes,
        }
    });
    moved.collect()
}

/// `edit`, one of a change that took another back, cut where one block's bytes end and the next
/// one's start. Only a moved edit brings bytes back, and it names them in the text that `held` is
/// measured in. Any other edit only takes bytes out, so it is no block's.
fn back_to(held: &[BlockBytes], edit: &Edit) -> Vec<EditOfABlock> {
    let Edit::Moved {
        at,
        text,
        from,
        bytes,
    } = edit
    else {
        return vec![EditOfABlock {
            edit: edit.clone(),
            block: None,
            where_it_lay: BTreeMap::new(),
        }];
    };
    let one_piece = |piece: Range<usize>| {
        let in_the_text = piece.start - bytes.start..piece.end - bytes.start;
        EditOfABlock {
            block: None,
            where_it_lay: where_it_lay(held, &piece),
            edit: Edit::Moved {
                at: at + in_the_text.start,
                text: text[in_the_text].to_string(),
                from: *from,
                bytes: piece,
            },
        }
    };
    cut_where_blocks_end(held, bytes)
        .into_iter()
        .map(one_piece)
        .collect()
}

/// `bytes` in pieces, first to last, none of which reaches across the edge of a block. `986..1046`
/// with the blocks above is `986..1044` and `1044..1046`.
fn cut_where_blocks_end(held: &[BlockBytes], bytes: &Range<usize>) -> Vec<Range<usize>> {
    let edges = held
        .iter()
        .flat_map(|held| [held.bytes.start, held.bytes.end])
        .filter(|edge| bytes.start < *edge && *edge < bytes.end);
    let cuts: BTreeSet<usize> = edges.chain([bytes.start, bytes.end]).collect();
    let cuts: Vec<usize> = cuts.into_iter().collect();
    cuts.windows(2).map(|ends| ends[0]..ends[1]).collect()
}

/// Where `piece`, which reaches across the edge of none of `held`, lay as each of them saw it. `986..1044` is in the
/// block of `now`, and in that of the `impl` around it, and above a block that began at 1,044.
fn where_it_lay(held: &[BlockBytes], piece: &Range<usize>) -> BTreeMap<BlockNumber, TypedIn> {
    let as_seen_by = |held: &BlockBytes| {
        if held.bytes.start <= piece.start && piece.end <= held.bytes.end {
            TypedIn::ThisStretch
        } else if piece.end <= held.bytes.start {
            TypedIn::AStretchAbove
        } else {
            TypedIn::Elsewhere
        }
    };
    let blocks = held.iter();
    blocks.map(|held| (held.block, as_seen_by(held))).collect()
}
