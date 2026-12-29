//! The findings of a document, counted, and where the bytes of a block are after one (§5.2 of the pieces
//! design, "An edit measured before a finding").

use std::cmp::{max, min};
use std::ops::Range;

use super::block::BlockNumber;
use super::own_changes::BlockBytes;

/// The number of a finding: a time that the nodes of a file's blocks were looked for and an edge moved, a
/// block was made or one was taken out. They are counted from 1 in each document, and 0 is before the
/// first. A document that is opened again counts from the start.
///
/// A finding changes no text, so no version and no change number says whether a block's text is from before
/// it. With `later` divided off the block of `now`, that block has 82 bytes before finding 1 and 59 after it,
/// both after change 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FindingNumber(pub u64);

impl FindingNumber {
    /// The number after this one: 2 after 1.
    pub fn next(self) -> FindingNumber {
        FindingNumber(self.0 + 1)
    }
}

/// Some bytes of the block number `block`, counted from its first byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InABlock {
    pub block: BlockNumber,
    pub range: Range<usize>,
}

/// Where the bytes that one block had before a finding are after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BytesFound {
    pub number: FindingNumber,
    /// Down the file. Bytes that no block holds after the finding are in none of them.
    pieces: Vec<Piece>,
}

/// Bytes that a block had, counted from its first one, and where they are now: in `block`, from its byte
/// `starts_at` on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    bytes: Range<usize>,
    block: BlockNumber,
    starts_at: usize,
}

impl BytesFound {
    /// What the finding `number` did with the bytes of `before`, where `now` has the blocks of the file after
    /// it, down the file. Both are measured in the one text there is.
    ///
    /// Block 1 was 986 to 1,068 and is 986 to 1,045 now, with block 2 from there to 1,068. So its bytes
    /// `0..59` are those from byte 0 of block 1, and `59..82` those from byte 0 of block 2.
    ///
    /// A block with no bytes has its place alone. That is in the block itself while it still reaches the
    /// place, and else in the highest one that does.
    pub fn of(number: FindingNumber, before: &BlockBytes, now: &[BlockBytes]) -> BytesFound {
        let shares_a_byte = |held: &&BlockBytes| {
            let shared = shared(&before.bytes, &held.bytes);
            shared.start < shared.end
        };
        let holders: Vec<&BlockBytes> = if before.bytes.is_empty() {
            let place = before.bytes.start;
            let itself = now.iter().filter(|held| held.block == before.block);
            let mut reaching = itself.chain(now).filter(|held| held.reaches(place));
            reaching.next().into_iter().collect()
        } else {
            now.iter().filter(shares_a_byte).collect()
        };
        let pieces = holders.into_iter().map(|held| {
            let shared = shared(&before.bytes, &held.bytes);
            Piece {
                starts_at: shared.start - held.bytes.start,
                bytes: shared.start - before.bytes.start..shared.end - before.bytes.start,
                block: held.block,
            }
        });
        BytesFound {
            number,
            pieces: pieces.collect(),
        }
    }

    /// The finding `number` for a block that had no text before it, or one between edges that were a guess: no
    /// byte of it is anywhere.
    pub fn nowhere(number: FindingNumber) -> BytesFound {
        BytesFound {
            number,
            pieces: Vec::new(),
        }
    }

    /// Where `range` of the block's text before the finding is after it, down the file. `None` when no block
    /// holds one of its bytes.
    ///
    /// A range is cut where one block's bytes end and the next one's begin: `50..70` above is `50..59` of
    /// block 1 and `0..11` of block 2. A range with no bytes is a point. One where two pieces meet is at the
    /// start of the lower one: 59 is byte 0 of block 2.
    pub fn where_is(&self, range: &Range<usize>) -> Option<Vec<InABlock>> {
        if range.is_empty() {
            let reaches_it =
                |piece: &&Piece| piece.bytes.start <= range.start && range.end <= piece.bytes.end;
            let holder = self.pieces.iter().rfind(reaches_it)?;
            return Some(vec![holder.now(range)]);
        }
        let parts = self.pieces.iter().filter_map(|piece| {
            let shared = shared(&piece.bytes, range);
            (shared.start < shared.end).then(|| piece.now(&shared))
        });
        let parts: Vec<InABlock> = parts.collect();
        let held: usize = parts.iter().map(|part| part.range.len()).sum();
        (held == range.len()).then_some(parts)
    }
}

impl Piece {
    /// `range`, which is in this piece, where it is now.
    fn now(&self, range: &Range<usize>) -> InABlock {
        let moved = |at: usize| at - self.bytes.start + self.starts_at;
        InABlock {
            block: self.block,
            range: moved(range.start)..moved(range.end),
        }
    }
}

/// The bytes that are in both. Its end is not after its start when there are none.
fn shared(one: &Range<usize>, other: &Range<usize>) -> Range<usize> {
    max(one.start, other.start)..min(one.end, other.end)
}
