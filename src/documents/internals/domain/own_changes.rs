//! The changes that one request on a document made to a file, and which block each text they put in
//! belongs to.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::workspace::{ChangeNumber, FilePath};

use super::block::BlockNumber;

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
    /// The change took another one back, and these are the bytes that the blocks typed in had
    /// before that one. What comes back goes into the block that had it.
    BackTo(Vec<BlockBytes>),
}

/// The bytes a block had in a text of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockBytes {
    pub block: BlockNumber,
    pub bytes: Range<usize>,
}

/// An edit of a file, and the block whose text it puts in, or `None` when it is no block's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditOfABlock {
    pub edit: Edit,
    pub block: Option<BlockNumber>,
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
    /// The blocks typed in, each once.
    pub fn blocks(&self) -> BTreeSet<BlockNumber> {
        match self {
            WhoseText::TypedIn(blocks) => blocks.iter().copied().collect(),
            WhoseText::BackTo(held) => held.iter().map(|held| held.block).collect(),
        }
    }

    /// `edits`, those of the change, each with the block whose text it puts in. They do together
    /// what the change did.
    ///
    /// Two blocks that touch, `986..1044` and `1044..1046`, both emptied by one change, get their
    /// text back as one edit of 60 bytes. It becomes two here, one of 58 bytes and one of 2.
    pub fn block_by_block(&self, edits: &[Edit]) -> Vec<EditOfABlock> {
        match self {
            WhoseText::TypedIn(blocks) => {
                let blocks = blocks.iter().copied().map(Some);
                let typed = edits.iter().cloned().zip(blocks);
                typed
                    .map(|(edit, block)| EditOfABlock { edit, block })
                    .collect()
            }
            WhoseText::BackTo(held) => edits.iter().flat_map(|edit| back_to(held, edit)).collect(),
        }
    }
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
        }];
    };
    let one_piece = |piece: Range<usize>| {
        let in_the_text = piece.start - bytes.start..piece.end - bytes.start;
        EditOfABlock {
            block: block_that_had(held, &piece),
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

fn block_that_had(held: &[BlockBytes], piece: &Range<usize>) -> Option<BlockNumber> {
    held.iter()
        .find(|held| held.bytes.start <= piece.start && piece.end <= held.bytes.end)
        .map(|held| held.block)
}
