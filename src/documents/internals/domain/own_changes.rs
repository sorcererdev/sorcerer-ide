//! The changes that one request on a document made to a file, and which block each text they put in
//! belongs to.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::workspace::{ChangeNumber, FilePath};

use super::block::BlockNumber;

use super::groups::Step;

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
    /// The change took a definition out. It puts no text in.
    NoBlocks,
    /// The change was made in the file and in no block: each text belongs to the shown block that holds the bytes it
    /// took the place of, and else to none. A text put where a block begins or ends is no block's.
    WhereItIs,
    /// The change took another one back, and these are the bytes that the blocks of the file had before
    /// that one. What comes back goes into each block that had it: the one of them that is shown, and those
    /// that are away. When no shown one had it, it goes into the shown block that is there now, and what no
    /// block had is no block's (see `in_a_block_there`).
    BackTo {
        held: Vec<BlockBytes>,
        /// The blocks that the text was typed in at first.
        typed_in: BTreeSet<BlockNumber>,
        /// What the person did that is undone, or made again.
        step: Step,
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
    /// what the change did. `blocks` are the shown ones of the file just before the change, down the file, and
    /// from its top.
    ///
    /// Two blocks that touch, `986..1044` and `1044..1046`, both emptied by one change, get their
    /// text back as one edit of 60 bytes. It becomes two here, one of 58 bytes and one of 2.
    pub fn block_by_block(&self, edits: &[Edit], blocks: &[BlockBytes]) -> Vec<EditOfABlock> {
        let in_blocks = |in_blocks: Vec<Option<BlockNumber>>| {
            let edits = edits.iter().zip(in_blocks);
            edits
                .map(|(edit, block)| EditOfABlock::put_in(edit, block))
                .collect()
        };
        match self {
            WhoseText::TypedIn(typed_in) => in_blocks(typed_in.iter().copied().map(Some).collect()),
            WhoseText::NoBlocks => in_blocks(vec![None; edits.len()]),
            WhoseText::WhereItIs => {
                let pieces = edits.iter().map(|edit| EditOfABlock::put_in(edit, None));
                one_after_another(pieces, blocks, EditOfABlock::in_the_block_that_holds_it)
            }
            WhoseText::BackTo { held, step, .. } => back_in_blocks(held, edits, blocks, *step),
        }
    }

    /// The blocks that a person typed the change in, or the first of the changes that this one takes back or makes
    /// again.
    pub fn typed_in(&self) -> BTreeSet<BlockNumber> {
        match self {
            WhoseText::TypedIn(typed_in) => typed_in.iter().copied().collect(),
            WhoseText::NoBlocks | WhoseText::WhereItIs => BTreeSet::new(),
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

    /// Whether the block has bytes above `place` and below it.
    fn holds_inside(&self, place: usize) -> bool {
        self.bytes.start < place && place < self.bytes.end
    }

    /// Whether the block has all the bytes of `replaced`, or has bytes on both sides of it where it is a place.
    fn holds(&self, replaced: &Range<usize>) -> bool {
        if replaced.is_empty() {
            self.holds_inside(replaced.start)
        } else {
            self.bytes.start <= replaced.start && replaced.end <= self.bytes.end
        }
    }
}

/// `edits`, those of a change that took another back, each with the block that the text it brings goes into.
/// `blocks` are the shown ones of the file just before the change.
///
/// The pieces are put in one after another, and each finds the blocks as the ones before left them. A
/// blank line and `later` come back at the end of `now`, and the block that `later` had is gone: both
/// are then in the block of `now`.
fn back_in_blocks(
    held: &[BlockBytes],
    edits: &[Edit],
    blocks: &[BlockBytes],
    step: Step,
) -> Vec<EditOfABlock> {
    let pieces = edits.iter().flat_map(|edit| back_to(held, edit));
    one_after_another(pieces, blocks, |piece, blocks| {
        piece.in_a_block_there(blocks, step)
    })
}

/// `pieces`, made one after another, each put by `in_a_block` in one of the blocks as the pieces before it left them.
/// `blocks` are the shown ones of the file just before the first.
fn one_after_another(
    pieces: impl Iterator<Item = EditOfABlock>,
    blocks: &[BlockBytes],
    in_a_block: impl Fn(EditOfABlock, &[BlockBytes]) -> EditOfABlock,
) -> Vec<EditOfABlock> {
    let start = (blocks.to_vec(), Vec::new());
    let (_, in_blocks) = pieces.fold(start, |(blocks, mut in_blocks), piece| {
        let piece = in_a_block(piece, &blocks);
        let blocks = blocks_after(&blocks, &piece);
        in_blocks.push(piece);
        (blocks, in_blocks)
    });
    in_blocks
}

impl EditOfABlock {
    /// This with the shown block that its text goes into now: one that had it, while that one still reaches the
    /// place. Else a text that was typed goes where it is seen: into the block above that ends
    /// there, so that a text which came after a block's last byte comes back to that block; or else the one that
    /// begins there.
    ///
    /// A definition that was deleted comes back as it was, so its texts go into no block for want of the one
    /// that had them. A blank line below it that no block had stays outside the shown block that touches it, and so
    /// does the text of a block that is away. Only a block with bytes on both sides of the place takes them in.
    ///
    /// An edit that brings nothing back is no block's, nor is a text at a place that no block reaches.
    fn in_a_block_there(self, blocks: &[BlockBytes], step: Step) -> EditOfABlock {
        let Edit::Moved { at: place, .. } = self.edit else {
            return self;
        };
        let reaching: Vec<&BlockBytes> =
            blocks.iter().filter(|block| block.reaches(place)).collect();
        let had_it = reaching.iter().find(|held| self.lay_in(held.block));
        let another = match step {
            Step::Deleted | Step::PutBack => reaching.iter().find(|held| held.holds_inside(place)),
            Step::Typed
            | Step::ShowedOffered
            | Step::TookOut
            | Step::Made
            | Step::Moved(_)
            | Step::ByAnAgent(_) => {
                let ends_there = reaching.iter().find(|held| held.bytes.end == place);
                ends_there.or(reaching.first())
            }
        };
        EditOfABlock {
            block: had_it.or(another).map(|held| held.block),
            ..self
        }
    }

    /// `edit`, which puts in a text that was not there before, in `block`.
    fn put_in(edit: &Edit, block: Option<BlockNumber>) -> EditOfABlock {
        EditOfABlock {
            edit: edit.clone(),
            block,
            where_it_lay: BTreeMap::new(),
        }
    }

    /// This in the shown block that has the bytes it takes the place of, if one has.
    fn in_the_block_that_holds_it(self, blocks: &[BlockBytes]) -> EditOfABlock {
        let replaced = self.edit.replaced();
        let holds_it = blocks.iter().find(|block| block.holds(&replaced));
        EditOfABlock {
            block: holds_it.map(|held| held.block),
            ..self
        }
    }

    /// Whether the text that comes back lay in `block`.
    fn lay_in(&self, block: BlockNumber) -> bool {
        self.where_it_lay.get(&block) == Some(&TypedIn::ThisStretch)
    }

    /// Where the text lies as the shown `block` sees it: in it, or above it when it goes into a block that
    /// `is_above` it. A text that goes into no block lies above the block that it lay above before. So a blank line
    /// comes back above an empty block that touches it, and not below.
    pub(super) fn as_seen_by_a_shown_one(
        &self,
        block: BlockNumber,
        is_above: impl Fn(BlockNumber) -> bool,
    ) -> TypedIn {
        let lies_above = match self.block {
            Some(goes_into) if goes_into == block => return TypedIn::ThisStretch,
            Some(goes_into) => is_above(goes_into),
            None => self.where_it_lay.get(&block) == Some(&TypedIn::AStretchAbove),
        };
        if lies_above {
            TypedIn::AStretchAbove
        } else {
            TypedIn::Elsewhere
        }
    }
}

/// `blocks`, those of a file from its top down, after `edit`.
fn blocks_after(blocks: &[BlockBytes], edit: &EditOfABlock) -> Vec<BlockBytes> {
    let place_of = |block: BlockNumber| blocks.iter().position(|held| held.block == block);
    let moved = blocks.iter().map(|held| {
        let place = place_of(held.block);
        let typed_in =
            edit.as_seen_by_a_shown_one(held.block, |typed_in| place_of(typed_in) < place);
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
