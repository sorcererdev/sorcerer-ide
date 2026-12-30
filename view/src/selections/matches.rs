//! The matches of a text that is looked for: where they are on a line, and which of them is next.

use std::ops::Range;

use crate::selections::position::Position;

/// The matches in a document, those of its top block first. They are counted from 0.
///
/// With matches at the bytes 3 and 9 of the only block, 3 is the one at or after byte 0, 9 is the one after byte
/// 3, and after byte 9 comes 3 again.
pub(crate) struct Matches<'a> {
    of_the_blocks: Vec<MatchesOfABlock<'a>>,
}

/// The matches in the text of the block with this number, the first first.
pub(crate) struct MatchesOfABlock<'a> {
    pub(crate) block: u64,
    pub(crate) stretches: &'a [Range<usize>],
}

impl<'a> Matches<'a> {
    pub(crate) fn of(blocks: impl Iterator<Item = MatchesOfABlock<'a>>) -> Matches<'a> {
        Matches {
            of_the_blocks: blocks.collect(),
        }
    }

    pub(crate) fn count(&self) -> usize {
        let each = self.of_the_blocks.iter();
        each.map(|block| block.stretches.len()).sum()
    }

    /// The start of the first match that does not start before `place`, or behind the last the first of all. `None`
    /// where there is no match.
    pub(crate) fn at_or_after(&self, place: Position) -> Option<Position> {
        self.start_of(self.starting_before(place), 0)
    }

    /// The start of the match that is `times` after `place`, which is at least 1. Behind the last comes the first.
    pub(crate) fn after(&self, place: Position, times: usize) -> Option<Position> {
        let past_the_place = Position {
            byte: place.byte + 1,
            ..place
        };
        self.start_of(
            self.starting_before(past_the_place),
            times.saturating_sub(1),
        )
    }

    /// The start of the match that is `times` before `place`, which is at least 1. A match that `place` is inside
    /// of starts before it. Before the first comes the last.
    pub(crate) fn before(&self, place: Position, times: usize) -> Option<Position> {
        let count = self.count();
        let back = times.checked_rem(count)?;
        self.start_of(self.starting_before(place), count - back)
    }

    /// Which match has `place` in it.
    pub(crate) fn number_at(&self, place: Position) -> Option<usize> {
        let before = self.starting_before(place);
        let is_in = |number: &usize| {
            self.stretch(*number).is_some_and(|(block, stretch)| {
                block == place.block && stretch.contains(&place.byte)
            })
        };
        // The match starts at the place, or it is the last of those that start before it.
        [Some(before), before.checked_sub(1)]
            .into_iter()
            .flatten()
            .find(is_in)
    }

    /// How many matches start before `place`.
    fn starting_before(&self, place: Position) -> usize {
        let mut before = 0;
        for one in &self.of_the_blocks {
            if one.block == place.block {
                let starts_before = |stretch: &Range<usize>| stretch.start < place.byte;
                return before + one.stretches.partition_point(starts_before);
            }
            before += one.stretches.len();
        }
        before
    }

    /// The start of the match that is `further` behind number `from`, going round the end.
    fn start_of(&self, from: usize, further: usize) -> Option<Position> {
        let count = self.count();
        let number = (from.checked_rem(count)? + further.checked_rem(count)?) % count;
        let (block, stretch) = self.stretch(number)?;
        Some(Position {
            block,
            byte: stretch.start,
        })
    }

    fn stretch(&self, number: usize) -> Option<(u64, &'a Range<usize>)> {
        let mut left = number;
        for one in &self.of_the_blocks {
            match one.stretches.get(left) {
                Some(stretch) => return Some((one.block, stretch)),
                None => left -= one.stretches.len(),
            }
        }
        None
    }
}
