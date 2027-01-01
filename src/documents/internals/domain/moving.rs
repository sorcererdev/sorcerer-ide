//! Moving a shown block with all that is under it: where it can go, and the document once it is there.

use std::ops::Range;

use crate::kernel::nesting::Nesting;

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::refusal::DocumentsRefusal;
use super::runs::depth_given;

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

/// Where a block stood as it went away, for the undo of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stood {
    pub block: BlockNumber,
    pub at: Spot,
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
    pub fn with_it_moved(&self, number: BlockNumber, to: Spot) -> Option<Document> {
        let list = ShownList::of(self);
        let run = list.nesting.run_of(list.index_of(number)?);
        let landing = list.landing_of(run, to)?;
        let (above_all, groups) = self.each_shown_with_those_away_below();
        let moved = landing
            .order_of(groups.len())
            .into_iter()
            .flat_map(|index| {
                let (shown, away) = groups[index].split_at(1);
                let shown = shown[0].clone().at_depth(landing.depth_at(index, &list));
                std::iter::once(shown).chain(away.iter().cloned())
            });
        Some(Document {
            blocks: above_all.iter().cloned().chain(moved).collect(),
            ..self.clone()
        })
    }

    /// The document with the shown block `number`, and all that is under it, as the last one right under `under`. Where it is
    /// right under that already it stays where it is. `None` where it cannot be there, as `under` is not shown or is one of
    /// those under it.
    pub fn with_it_last_under(&self, number: BlockNumber, under: BlockNumber) -> Option<Document> {
        let list = ShownList::of(self);
        let at = list.index_of(number)?;
        if list.spot_of(at).under == Some(under) {
            return Some(self.clone());
        }
        let last = list.last_under(list.index_of(under)?);
        let to = Spot {
            under: Some(under),
            behind: list.number_at(last),
        };
        self.with_it_moved(number, to)
    }

    /// Where each of `blocks` stands that is shown and has a role, top first.
    pub fn where_they_stand(&self, blocks: &[BlockNumber]) -> Vec<Stood> {
        let list = ShownList::of(self);
        let shown = self.blocks().enumerate();
        let asked_for =
            shown.filter(|(_, shown)| shown.role().is_some() && blocks.contains(&shown.number()));
        asked_for
            .map(|(at, shown)| Stood {
                block: shown.number(),
                at: list.spot_of(at),
            })
            .collect()
    }

    /// The document with an away block in the list where it stood, and as deep as that is, so that it can be shown there. The
    /// place that it had in the list is not used: an answer may have come there since. Where the block that it was under is
    /// not shown, nothing changes.
    ///
    /// In `a(b(c) d) e` the blocks `d` and then `c` went, and the answer `r` came under `b`. `c` is back behind nothing under
    /// `b`, above `r`, and then `d` is back behind `b`, below `r`.
    pub(super) fn with_it_where_it_stood(&self, stood: Stood) -> Document {
        let list = ShownList::of(self);
        let landing = list.landing_of(0..0, stood.at);
        let it = self.shown_or_away(stood.block).cloned();
        let (Some(landing), Some(it)) = (landing, it) else {
            return self.clone();
        };
        let mut blocks = self.with_depths_as_read(&list).blocks;
        blocks.retain(|block| block.number() != stood.block);
        let above = list.number_at(landing.below);
        let above = above.and_then(|above| blocks.iter().position(|it| it.number() == above));
        let index = above.map_or(0, |above| above + 1);
        let depth = landing.depth_to_give(depth_given(&it), &list);
        blocks.insert(index, it.at_depth(depth));
        Document {
            blocks,
            ..self.clone()
        }
    }

    /// The document with each shown block as deep as it is read, so that a block above it changes nothing of that.
    fn with_depths_as_read(&self, list: &ShownList) -> Document {
        let mut depths = (0..list.numbers.len()).map(|index| list.nesting.depth(index));
        let as_read = |block: &Block| {
            let depth = block.is_shown().then(|| depths.next()).flatten();
            match depth {
                Some(depth) => block.clone().at_depth(depth),
                None => block.clone(),
            }
        };
        Document {
            blocks: self.blocks.iter().map(as_read).collect(),
            ..self.clone()
        }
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

    /// Where the blocks at `run` are once they are at `to`. An empty run is a block that is not among the shown ones yet.
    fn landing_of(&self, run: Range<usize>, to: Spot) -> Option<Landing> {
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

    /// The depth to give a block there that had the depth `given`: that one, where it is read there as it is to be.
    fn depth_to_give(&self, given: usize, list: &ShownList) -> usize {
        let deepest = self.below.map_or(0, |below| list.nesting.depth(below) + 1);
        if given.min(deepest) == self.depth {
            given
        } else {
            self.depth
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
}
