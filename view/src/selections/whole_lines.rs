//! Whole lines: the one place that works out where lines start and end for a range of lines.

use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::text::DocumentText;

/// The whole lines `first` to `last` of the document, counted from 0, line ends included, one byte
/// or two. `None` where there is no such line.
///
/// In `one\ntwo\n`, lines 0 to 0 cover bytes 0 to 4, and in `one\r\ntwo\r\n` they cover 0 to 5.
pub(crate) fn whole_lines(first: usize, last: usize, text: &DocumentText) -> Option<Covered> {
    let (first, last) = (text.line(first)?, text.line(last)?);
    Some(Covered {
        start: first.at(first.start()),
        end: last.at(last.past_the_line_end()),
        whole_lines: true,
    })
}

/// The same for the lines that hold `from` and `to`, given in any order.
pub(crate) fn whole_lines_between(
    from: Position,
    to: Position,
    text: &DocumentText,
) -> Option<Covered> {
    let (from, to) = (text.number_of_line_at(from)?, text.number_of_line_at(to)?);
    whole_lines(from.min(to), from.max(to), text)
}

/// `covered`, or the whole lines it touches where it is characters of more than one line and no more
/// than blanks are before it on the first and after it on the last. Taking it out would leave a line
/// of blanks: in `ab` and `cd` below it, `ab`, the line end and `cd` are both lines.
pub(crate) fn or_lines_left_blank(covered: Covered, text: &DocumentText) -> Option<Covered> {
    let first = text.number_of_line_at(covered.start)?;
    let last = text.number_of_line_at(covered.end)?;
    let only_blanks_before = covered.start.byte <= text.line(first)?.first_non_blank();
    let only_blanks_after = text
        .line(last)?
        .characters()
        .filter(|(at, _)| *at >= covered.end.byte)
        .all(|(_, character)| matches!(character, ' ' | '\t'));
    if !covered.whole_lines && first < last && only_blanks_before && only_blanks_after {
        whole_lines(first, last, text)
    } else {
        Some(covered)
    }
}
