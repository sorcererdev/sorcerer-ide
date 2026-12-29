//! Shifting: what `shift_right` and `shift_left` do to whole lines, and where they leave the cursor.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::Sideways;
use crate::actions::edits::{LONGEST_TEXT, Landing, MadeOf, OnItsLine, Replaced};
use crate::selections::indentation::{Indentation, Level};
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::text::{DocumentText, Line};

/// How lines are shifted: `2 >` on a selection is two levels to the right.
#[derive(Clone, Copy)]
pub(crate) struct Shift {
    pub(crate) way: Sideways,
    pub(crate) levels: usize,
}

impl Shift {
    /// The edits that shift each line that has some of what is `covered`, by the level of its block. A line with
    /// nothing but blanks stays as it is, and so does one that begins in the block above.
    pub(crate) fn of_the_lines_of(
        self,
        covered: &[Covered],
        text: &DocumentText,
        blocks: &[WireBlock],
    ) -> Vec<Replaced> {
        let lines: BTreeSet<usize> = covered
            .iter()
            .filter_map(|covered| lines_of(covered, text))
            .flatten()
            .filter(|number| begins_with_text(*number, text))
            .collect();
        let shift = self.no_longer_than_can_be_told(lines.len());
        blocks
            .iter()
            .flat_map(|block| shift.of_those_in(block, &lines, text, blocks))
            .collect()
    }

    /// The same, but of a number of levels that is far too large for so many `lines` only as many as make the edits
    /// too long to be sent. So `99999999999 >` does not make a text of that length first.
    fn no_longer_than_can_be_told(self, lines: usize) -> Shift {
        Shift {
            levels: self.levels.min(LONGEST_TEXT / lines.max(1) + 1),
            ..self
        }
    }

    /// The edits of those of `lines` that are in `block`.
    fn of_those_in(
        self,
        block: &WireBlock,
        lines: &BTreeSet<usize>,
        text: &DocumentText,
        blocks: &[WireBlock],
    ) -> Vec<Replaced> {
        let its_lines = text.lines_of_the_block(block.number).unwrap_or_default();
        let mut in_it = lines.range(its_lines).peekable();
        let start = Position {
            block: block.number,
            byte: 0,
        };
        // The level is read off all the lines of the block, so not for one that has none to shift.
        let indentation = in_it
            .peek()
            .and_then(|_| Indentation::around(start, text, blocks));
        let Some(level) = indentation.map(|indentation| indentation.level()) else {
            return Vec::new();
        };
        in_it
            .filter_map(|number| text.line(*number))
            .map(|line| self.of_line(line, level))
            .collect()
    }

    /// The indentation that `line` then has, in place of the one it is drawn with.
    fn of_line(self, line: Line, level: Level) -> Replaced {
        let indent = line.into_drawn_indent();
        Replaced {
            text: match self.way {
                Sideways::Right => level.deeper(indent, self.levels),
                Sideways::Left => (0..self.levels)
                    .fold(indent, |left, _| level.less(left))
                    .to_string(),
            },
            made_of: MadeOf::TextPutIn,
            ..Replaced::by_nothing(line.at(line.edge()), indent.len())
        }
    }
}

/// The numbers of the lines that have some of what is `covered`, or of the one that an empty range is on.
fn lines_of(covered: &Covered, text: &DocumentText) -> Option<RangeInclusive<usize>> {
    let first = text.number_of_line_at(covered.start)?;
    let last = text
        .character_before(covered.end)
        .and_then(|last| text.number_of_line_at(last));
    Some(first..=last.map_or(first, |last| last.max(first)))
}

fn begins_with_text(number: usize, text: &DocumentText) -> bool {
    !text.is_begun_above(number) && text.line(number).is_some_and(|line| line.has_text())
}

/// The cursor on the first character of the first line of what is `covered`, once that is shifted.
pub(crate) fn landing_on_the_first_line(covered: &Covered, text: &DocumentText) -> Landing {
    let line = text.line_at(covered.start);
    Landing {
        then: OnItsLine::GoesToTheFirstNonBlank,
        ..Landing::at(line.map_or(covered.start, |line| line.at(line.edge())))
    }
}
