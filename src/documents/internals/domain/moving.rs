//! Moving a shown block with all that is under it: where it can go, and the document once it is there.

use std::ops::Range;

use crate::kernel::nesting::Nesting;

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::refusal::DocumentsRefusal;

/// Which way a block is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// It changes places with the one above it that is under the same block.
    Up,
    /// It changes places with the one below it that is under the same block.
    Down,
    /// It goes below all that is under the block that it was under, and is as deep as that one.
    Out,
    /// It is the last one under the block above it that was as deep.
    In,
}

/// A place among the shown blocks, as a person sees it: under which block, and behind which of those that are under the
/// same one.
///
/// It names no line of the list, so it is still right once an answer came in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// `None` is under no block, at depth 0.
    pub under: Option<BlockNumber>,
    /// `None` is the first one there.
    pub behind: Option<BlockNumber>,
}

/// A block that a person moved, for the undo and the redo of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    pub block: BlockNumber,
    pub from: Spot,
    pub to: Spot,
}

/// A document in which a block was moved.
pub struct WithItMoved {
    pub document: Document,
    /// The blocks that have another depth now, top first.
    pub of_another_depth: Vec<BlockNumber>,
}

/// The shown blocks as they are nested.
struct ShownList {
    numbers: Vec<BlockNumber>,
    nesting: Nesting,
}

/// Where a run goes among the shown blocks.
struct Landing {
    run: Range<usize>,
    /// The block that it stands below. `None` is above all.
    below: Option<usize>,
    depth: usize,
}

impl Document {
    /// What moving the shown block `number` that way comes to. It is refused as `NowhereToMove` where there is no place
    /// that way: the last one under its block has nothing to change places with below it.
    ///
    /// ```text
    /// a            a
    ///   b            d
    ///     c    ->    b
    ///   d              c
    /// e            e
    /// ```
    ///
    /// Here `b` went down. No other block is under another one than before, whichever way a block goes.
    pub fn move_of(
        &self,
        number: BlockNumber,
        direction: Direction,
    ) -> Result<Moved, DocumentsRefusal> {
        let has_a_role = self.block(number)?.role().is_some();
        let list = ShownList::of(self);
        let at = list.index_of(number);
        let at = at.ok_or(DocumentsRefusal::NoSuchBlock { block: number })?;
        // A block of the code is at depth 0, and is given no other.
        let may_go = has_a_role || direction != Direction::In;
        let to = list.spot_towards(at, direction).filter(|_| may_go);
        Ok(Moved {
            block: number,
            from: list.spot_of(at),
            to: to.ok_or(DocumentsRefusal::NowhereToMove {
                block: number,
                to: direction,
            })?,
        })
    }

    /// The document with the shown block `number`, and all that is under it, at `to`. Where the one that it is to be behind
    /// is not there any more, it is the first one there. `None` where it cannot be there: it, or the block that it is to be
    /// under, is not shown.
    ///
    /// An away block goes along with the shown one above it, so an undo of what was done before shows it where it was.
    ///
    /// Each other block is given the depth that it was read at, so that it is under the same block as before.
    pub fn with_it_moved(&self, number: BlockNumber, to: Spot) -> Option<WithItMoved> {
        let list = ShownList::of(self);
        let landing = list.landing_of(number, to)?;
        let (above_all, groups) = self.each_shown_with_those_away_below();
        let in_order = landing.order_of(groups.len());
        let numbers = &list.numbers;
        let depths = in_order.iter().map(|index| landing.depth_at(*index, &list));
        let of_another_depth = in_order.iter().zip(depths.clone());
        let of_another_depth = of_another_depth
            .filter(|(index, depth)| groups[**index][0].is_given_another_depth(*depth))
            .map(|(index, _)| numbers[*index])
            .collect();
        let moved = in_order.iter().zip(depths).flat_map(|(index, depth)| {
            let (shown, away) = groups[*index].split_at(1);
            let shown = shown[0].clone().at_depth(depth);
            std::iter::once(shown).chain(away.iter().cloned())
        });
        let blocks = above_all.iter().cloned().chain(moved).collect();
        Some(WithItMoved {
            document: Document {
                blocks,
                ..self.clone()
            },
            of_another_depth,
        })
    }

    /// The away blocks above every shown one, and then each shown block with the away ones right below it.
    fn each_shown_with_those_away_below(&self) -> (&[Block], Vec<&[Block]>) {
        let first = self.blocks.iter().position(Block::is_shown);
        let (above_all, rest) = self.blocks.split_at(first.unwrap_or(self.blocks.len()));
        let groups = rest.chunk_by(|_, below| !below.is_shown());
        (above_all, groups.collect())
    }
}

impl ShownList {
    fn of(document: &Document) -> ShownList {
        ShownList {
            numbers: document.blocks().map(Block::number).collect(),
            nesting: document.nesting(),
        }
    }

    fn index_of(&self, number: BlockNumber) -> Option<usize> {
        self.numbers.iter().position(|shown| *shown == number)
    }

    fn number_at(&self, index: Option<usize>) -> Option<BlockNumber> {
        index.map(|index| self.numbers[index])
    }

    fn spot_of(&self, at: usize) -> Spot {
        Spot {
            under: self.number_at(self.nesting.above(at)),
            behind: self.number_at(self.before(at)),
        }
    }

    /// The nearest block above the one at `at` that is under the same block.
    fn before(&self, at: usize) -> Option<usize> {
        let under = self.nesting.above(at);
        let first = under.map_or(0, |under| under + 1);
        let depth = self.nesting.depth(at);
        (first..at).rfind(|index| self.nesting.depth(*index) == depth)
    }

    /// The nearest block below the one at `at` that is under the same block.
    fn after(&self, at: usize) -> Option<usize> {
        let next = self.nesting.run_of(at).end;
        let is_there = next < self.numbers.len();
        (is_there && self.nesting.depth(next) == self.nesting.depth(at)).then_some(next)
    }

    /// The last block that is right under the one at `at`.
    fn last_under(&self, at: usize) -> Option<usize> {
        let run = self.nesting.run_of(at);
        let depth = self.nesting.depth(at) + 1;
        (at + 1..run.end).rfind(|index| self.nesting.depth(*index) == depth)
    }

    fn spot_towards(&self, at: usize, direction: Direction) -> Option<Spot> {
        let under = self.nesting.above(at);
        let (under, behind) = match direction {
            Direction::Up => (under, self.before(self.before(at)?)),
            Direction::Down => (under, Some(self.after(at)?)),
            Direction::Out => (self.nesting.above(under?), under),
            Direction::In => {
                let before = self.before(at)?;
                (Some(before), self.last_under(before))
            }
        };
        Some(Spot {
            under: self.number_at(under),
            behind: self.number_at(behind),
        })
    }

    fn landing_of(&self, number: BlockNumber, to: Spot) -> Option<Landing> {
        let run = self.nesting.run_of(self.index_of(number)?);
        let is_elsewhere = |index: &usize| !run.contains(index);
        let under = match to.under {
            Some(under) => Some(self.index_of(under).filter(is_elsewhere)?),
            None => None,
        };
        let behind = to.behind.and_then(|behind| self.index_of(behind));
        let behind = behind
            .filter(is_elsewhere)
            .filter(|behind| self.nesting.above(*behind) == under);
        // The block that it goes out of has it in its run still.
        let last_of_it = |behind| self.nesting.run_of(behind).rfind(is_elsewhere);
        Some(Landing {
            below: behind.and_then(last_of_it).or(under),
            depth: under.map_or(0, |under| self.nesting.depth(under) + 1),
            run,
        })
    }
}

impl Landing {
    /// The indices of the `count` shown blocks, in the order that they have once the run is there.
    fn order_of(&self, count: usize) -> Vec<usize> {
        let split = self.below.map_or(0, |below| below + 1);
        let others = |range: Range<usize>| range.filter(|index| !self.run.contains(index));
        let above = others(0..split);
        above
            .chain(self.run.clone())
            .chain(others(split..count))
            .collect()
    }

    /// How deep the block at `index` is then.
    fn depth_at(&self, index: usize, list: &ShownList) -> usize {
        let depth = list.nesting.depth(index);
        if self.run.contains(&index) {
            depth - list.nesting.depth(self.run.start) + self.depth
        } else {
            depth
        }
    }
}

impl Block {
    /// This block `depth` deep. One with no role is at depth 0 for good.
    fn at_depth(self, depth: usize) -> Block {
        let role = self.role().cloned();
        let role = role.map(|role| super::role::Role { depth, ..role });
        self.with_role(role)
    }

    fn is_given_another_depth(&self, depth: usize) -> bool {
        self.role().is_some_and(|role| role.depth != depth)
    }
}
