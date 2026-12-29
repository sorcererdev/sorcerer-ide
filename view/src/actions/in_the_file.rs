//! An edit of the text as it is drawn, turned into the edit of the file that does the same.

use std::ops::Range;

use crate::actions::edits::{Landing, Replaced};
use crate::selections::hidden_indent::HiddenIndent;

/// An edit of a block that hides an indentation, and what it is in the file.
///
/// A line of the file is what is hidden and the line as it is drawn, and a line with nothing drawn on it is
/// empty in the file. So the lines that an edit touches are put together as they are drawn after it, and then
/// written as lines of the file. With four blanks hidden, `x` typed on an empty line is `    x`, and the `}` of
/// `    }` taken out takes the four blanks with it.
pub(crate) struct InTheFile<'a> {
    /// The edit in the file.
    pub(crate) replaced: Replaced,
    /// The bytes that the edit was asked for.
    asked: Range<usize>,
    /// What is drawn after the edit from the start of its first line up to the end of its text.
    drawn: String,
    /// What is drawn behind that on the line it ends on.
    behind: &'a str,
    hidden: &'a HiddenIndent,
}

impl<'a> InTheFile<'a> {
    /// `edit` in the file, of a block with the text `text`, that hides `hidden`.
    pub(crate) fn of(edit: Replaced, text: &'a str, hidden: &'a HiddenIndent) -> InTheFile<'a> {
        let first = DrawnLine::at(edit.bytes.start, text, hidden);
        let before = &text[first.edge.min(edit.bytes.start)..edit.bytes.start];
        let drawn = format!("{before}{}", edit.text);
        let end = end_in(text, hidden, edit.bytes.end, &drawn);
        let whole = hidden.before_the_lines_of(&format!("{drawn}{}", end.behind));
        let in_place = &whole[..whole.len() - end.behind.len()];
        let kept = &text[first.start..edit.bytes.start];
        let (start, put_in) = in_place
            .strip_prefix(kept)
            .map_or((first.start, in_place), |rest| (edit.bytes.start, rest));
        InTheFile {
            replaced: Replaced {
                bytes: start..end.byte,
                text: put_in.to_string(),
                ..edit
            },
            asked: edit.bytes,
            drawn,
            behind: end.behind,
            hidden,
        }
    }

    /// Whether `landing` is where this edit was asked for.
    pub(crate) fn has(&self, landing: &Landing) -> bool {
        self.replaced.block == landing.at.block
            && (self.asked.start..=self.asked.end).contains(&landing.at.byte)
    }

    /// `landing`, which goes back over drawn text, going back over that of the file: for `a\nb` with four
    /// blanks hidden, 2 back to the line end is 6 back.
    pub(crate) fn landing(&self, landing: Landing) -> Landing {
        let back_to = self.drawn.len().saturating_sub(landing.back);
        let passed_over = self.length_up_to(self.drawn.len());
        Landing {
            back: passed_over - self.length_up_to(self.drawn.floor_char_boundary(back_to)),
            ..landing
        }
    }

    /// How many bytes of the file are before `byte` of what is drawn. The start of a line with something on it
    /// is behind the blanks that are hidden there.
    fn length_up_to(&self, byte: usize) -> usize {
        let (before, after) = self.drawn.split_at(byte);
        let is_at_a_start = before.is_empty() || before.ends_with('\n');
        let has_text_there =
            has_a_character(after) || (after.is_empty() && !self.behind.is_empty());
        let hidden_there = if is_at_a_start && has_text_there {
            self.hidden.as_str().len()
        } else {
            0
        };
        self.hidden.before_the_lines_of(before).len() + hidden_there
    }
}

/// Whether the first line of `text` has something before its line end.
fn has_a_character(text: &str) -> bool {
    !text.is_empty() && !text.starts_with(['\n', '\r'])
}

/// Where an edit ends in the file.
struct End<'a> {
    byte: usize,
    /// What is drawn there on the line that goes on.
    behind: &'a str,
}

/// The end of an edit that was asked for up to `byte` of `text`, and that leaves `drawn` before it. At the start
/// of a line, where `drawn` leaves no line begun, that line is not touched. Otherwise what is drawn of it goes
/// on behind `drawn`, and what is hidden of it goes.
fn end_in<'a>(text: &'a str, hidden: &HiddenIndent, byte: usize, drawn: &str) -> End<'a> {
    let last = DrawnLine::at(byte, text, hidden);
    let leaves_no_line_begun = drawn.is_empty() || drawn.ends_with('\n');
    if byte == last.start && leaves_no_line_begun {
        return End { byte, behind: "" };
    }
    let byte = byte.max(last.edge);
    End {
        byte,
        behind: &text[byte..last.end.max(byte)],
    }
}

/// The bytes of one line of a block's text.
struct DrawnLine {
    start: usize,
    /// Where it is drawn from.
    edge: usize,
    /// Where its line end is.
    end: usize,
}

impl DrawnLine {
    /// The line of `text` that `byte` is on.
    fn at(byte: usize, text: &str, hidden: &HiddenIndent) -> DrawnLine {
        let start = text[..byte].rfind('\n').map_or(0, |line_end| line_end + 1);
        let line = text[start..].split('\n').next().unwrap_or_default();
        let line = line.strip_suffix('\r').unwrap_or(line);
        DrawnLine {
            start,
            edge: start + hidden.length_in(line),
            end: start + line.len(),
        }
    }
}
