//! The matches of a text that is looked for: where they are on a line, and which of them is next.

use std::ops::Range;

use crate::selections::position::Position;

/// A text to look for, which is not empty and is found on one line. In small letters it is found in any case, and
/// with a capital in it the case counts: `time` finds `Time` too, and `Time` finds only itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sought {
    characters: Vec<char>,
    case: Case,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Any,
    AsTyped,
}

impl Sought {
    /// `None` for an empty text, which is nothing to look for.
    pub fn of(text: &str) -> Option<Sought> {
        let case = if text.contains(char::is_uppercase) {
            Case::AsTyped
        } else {
            Case::Any
        };
        (!text.is_empty()).then(|| Sought {
            characters: text.chars().collect(),
            case,
        })
    }

    /// The bytes of `line` that match, the first first. No two share a character: `aa` is in `aaaa` twice.
    pub fn stretches_in(&self, line: &str) -> impl Iterator<Item = Range<usize>> {
        let mut searched_up_to = 0;
        std::iter::from_fn(move || {
            let found = self.first_in(&line[searched_up_to..])?;
            let stretch = searched_up_to + found.start..searched_up_to + found.end;
            searched_up_to = stretch.end;
            Some(stretch)
        })
    }

    /// The first bytes of `text` that match.
    pub fn first_in(&self, text: &str) -> Option<Range<usize>> {
        text.char_indices().find_map(|(start, _)| {
            let length = self.length_at_the_start_of(&text[start..])?;
            Some(start..start + length)
        })
    }

    /// How many bytes at the start of `text` match. It goes letter by letter, as the small form of a letter may
    /// be longer or shorter than the letter: `İ` has two bytes, and its small form three.
    fn length_at_the_start_of(&self, text: &str) -> Option<usize> {
        let mut left = text.chars();
        let mut sought = self.characters.iter();
        let is_there =
            sought.all(|character| left.next().is_some_and(|one| self.is(one, *character)));
        is_there.then(|| text.len() - left.as_str().len())
    }

    fn is(&self, one: char, sought: char) -> bool {
        match self.case {
            Case::AsTyped => one == sought,
            Case::Any if one.is_ascii() && sought.is_ascii() => one.eq_ignore_ascii_case(&sought),
            Case::Any => one.to_lowercase().eq(sought.to_lowercase()),
        }
    }
}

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
