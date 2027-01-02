//! Moving a shown block up or down the list, with the exchange that it is in: where it can go, and the document once it is
//! there.

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::refusal::DocumentsRefusal;

/// Which way a block is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// It changes places with what is above it.
    Up,
    /// It changes places with what is below it.
    Down,
}

/// A place among the shown blocks.
///
/// It names no line of the list, so it is still right once an answer came in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The first block of what stands above, which may be a whole exchange. `None` is the top.
    pub behind: Option<BlockNumber>,
}

/// A block that a person moved, for the undo and the redo of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    /// The one that the person named.
    pub block: BlockNumber,
    /// The first block of its exchange, which stays in it. A later task can take the code `block` from there.
    pub head: BlockNumber,
    pub from: Spot,
    pub to: Spot,
}

/// The blocks of a document as they move.
struct Pieces {
    /// The away blocks above every shown one.
    above_all: Vec<Block>,
    /// Each block that stands alone and each exchange, with the away blocks right below it.
    pieces: Vec<Vec<Block>>,
}

impl Document {
    /// What moving the shown block `number` that way comes to. It changes places with the block or the whole exchange beside
    /// it, and all of its own exchange goes along. It is refused as `NowhereToMove` at either end of the list.
    ///
    /// ```text
    /// 1  text             1  text
    /// 2  question         4  text
    /// 3  answer of 2  ->  2  question
    /// 4  text             3  answer of 2
    /// ```
    ///
    /// Here 2 or 3 went down, or 4 went up.
    pub fn move_of(
        &self,
        number: BlockNumber,
        direction: Direction,
    ) -> Result<Moved, DocumentsRefusal> {
        self.block(number)?;
        let pieces = Pieces::of(self);
        let at = pieces.index_of(number);
        let at = at.ok_or(DocumentsRefusal::NoSuchBlock { block: number })?;
        let to = pieces.spot_towards(at, direction);
        Ok(Moved {
            block: number,
            head: self.exchange_of(number)[0],
            from: pieces.spot_behind(at.checked_sub(1)),
            to: to.ok_or(DocumentsRefusal::NowhereToMove {
                block: number,
                to: direction,
            })?,
        })
    }

    /// The document with the shown block `number`, and its whole exchange, at `to`. Where the block that it is to be behind is
    /// not there any more, it is the first one. `None` where it is not shown itself.
    ///
    /// An away block goes along with the shown one above it, so an undo of what was done before shows it where it was.
    pub fn with_it_moved(&self, number: BlockNumber, to: Spot) -> Option<Document> {
        self.block(number).ok()?;
        let moved = Pieces::of(self).with_it_moved(number, to)?;
        Some(self.clone().with_order(moved.in_order()))
    }
}

impl Pieces {
    fn of(document: &Document) -> Pieces {
        let heads = document.heads();
        let together = document
            .blocks
            .chunk_by(|above, below| heads.of(above) == heads.of(below));
        let start = Pieces {
            above_all: Vec::new(),
            pieces: Vec::new(),
        };
        together.fold(start, Pieces::with)
    }

    /// This with `together` below all: a piece of its own, or part of the last one where none of it is shown.
    fn with(mut self, together: &[Block]) -> Pieces {
        if together.iter().any(Block::is_shown) {
            self.pieces.push(together.to_vec());
        } else {
            let last = self.pieces.last_mut().unwrap_or(&mut self.above_all);
            last.extend_from_slice(together);
        }
        self
    }

    fn index_of(&self, number: BlockNumber) -> Option<usize> {
        let has_it = |piece: &Vec<Block>| {
            let mut shown = piece.iter().filter(|block| block.is_shown());
            shown.any(|block| block.number() == number)
        };
        self.pieces.iter().position(has_it)
    }

    fn spot_behind(&self, above: Option<usize>) -> Spot {
        let above = above.and_then(|above| {
            let mut blocks = self.pieces[above].iter();
            blocks.find(|block| block.is_shown())
        });
        Spot {
            behind: above.map(Block::number),
        }
    }

    fn spot_towards(&self, at: usize, direction: Direction) -> Option<Spot> {
        match direction {
            Direction::Up => {
                let beside = at.checked_sub(1)?;
                Some(self.spot_behind(beside.checked_sub(1)))
            }
            Direction::Down => {
                let beside = Some(at + 1).filter(|beside| *beside < self.pieces.len())?;
                Some(self.spot_behind(Some(beside)))
            }
        }
    }

    fn with_it_moved(mut self, number: BlockNumber, to: Spot) -> Option<Pieces> {
        let it = self.pieces.remove(self.index_of(number)?);
        let above = to.behind.and_then(|behind| self.index_of(behind));
        self.pieces.insert(above.map_or(0, |above| above + 1), it);
        Some(self)
    }

    fn in_order(self) -> Vec<Block> {
        let pieces = self.pieces.into_iter().flatten();
        self.above_all.into_iter().chain(pieces).collect()
    }
}
