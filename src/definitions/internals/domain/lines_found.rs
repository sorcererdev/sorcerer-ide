//! The lines of a text that have what is looked for, and the first such lines of the whole repository.

use std::collections::BTreeMap;
use std::iter;
use std::ops::Range;

use crate::kernel::hash::Version;
use crate::kernel::sought::Sought;

use super::repository::{FoundRow, Rest};

/// The most rows that a search for lines gives.
pub const MOST_LINES: usize = 200;

/// The most characters of a line that a row has.
const LONGEST_PIECE: usize = 200;

/// A first match that ends behind this many characters of its line would often be out of sight.
const IN_SIGHT: usize = 40;

/// How many characters are shown before such a match.
const BEFORE_THE_MATCH: usize = 20;

/// Stands in front of a piece that does not begin where its line does.
const CUT_OFF: &str = "...";

/// A line that has what is looked for, as a list shows it. With `self.time` looked for, version A of
/// `src/platform/adapters/fixed_clock.rs` has the line 36, whose piece is `self.time` with all of it marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundLine {
    /// Counted from 1.
    pub number: usize,
    /// Where the first match begins, in the whole text of the file.
    pub byte: usize,
    /// The version of that text.
    pub version: Version,
    /// The line without the blanks at its ends, and each tab as one blank. It has 200 characters at most, and the first
    /// match is always near its start.
    pub piece: String,
    /// The bytes of `piece` that match, the first first.
    pub in_piece: Vec<Range<usize>>,
}

/// The first lines of `text`, whose version is `version`, that have `sought`, and at most `most` of them. A line with two
/// matches is there once.
pub fn lines_with(sought: &Sought, text: &str, version: Version, most: usize) -> Vec<FoundLine> {
    let mut from = Some(LineStart { byte: 0, number: 1 });
    let lines_with_a_match = iter::from_fn(move || {
        let line = Line::with_the_next_match(sought, text, from?)?;
        from = line.start_of_the_next();
        Some(line)
    });
    lines_with_a_match
        .filter_map(|line| line.found(sought, version))
        .take(most)
        .collect()
}

/// Where a line begins, and its number, counted from 1.
#[derive(Clone, Copy)]
struct LineStart {
    byte: usize,
    number: usize,
}

/// A line of `text`.
struct Line<'a> {
    text: &'a str,
    start: LineStart,
    /// Where its line end is, or the end of the text.
    end: usize,
}

impl<'a> Line<'a> {
    /// The line in which the first match behind `from` begins.
    ///
    /// The whole text is searched at once and not line by line, as most texts have no match at all.
    fn with_the_next_match(sought: &Sought, text: &'a str, from: LineStart) -> Option<Line<'a>> {
        let found = from.byte + sought.first_in(&text[from.byte..])?.start;
        let before = &text[from.byte..found];
        let line_ends = before.bytes().filter(|byte| *byte == b'\n').count();
        let start = before
            .rfind('\n')
            .map_or(from.byte, |line_end| from.byte + line_end + 1);
        Some(Line {
            text,
            start: LineStart {
                byte: start,
                number: from.number + line_ends,
            },
            end: text[found..]
                .find('\n')
                .map_or(text.len(), |line_end| found + line_end),
        })
    }

    /// `None` for the last line.
    fn start_of_the_next(&self) -> Option<LineStart> {
        (self.end < self.text.len()).then_some(LineStart {
            byte: self.end + 1,
            number: self.start.number + 1,
        })
    }

    /// The line without its line end, which is `\n` or `\r\n`.
    fn content(&self) -> &'a str {
        let line = &self.text[self.start.byte..self.end];
        line.strip_suffix('\r').unwrap_or(line)
    }

    /// The line as a list shows it. `None` where the match goes on behind the line: then the line itself has none.
    fn found(&self, sought: &Sought, version: Version) -> Option<FoundLine> {
        let content = self.content();
        let first = sought.first_in(content)?;
        let piece = Piece::around(&first, content);
        Some(FoundLine {
            number: self.start.number,
            byte: self.start.byte + first.start,
            version,
            in_piece: piece.marks(sought),
            piece: piece.shown(),
        })
    }
}

/// The part of a line that a row has.
struct Piece<'a> {
    /// `...` or nothing.
    cut_off: &'static str,
    text: &'a str,
}

impl<'a> Piece<'a> {
    /// The piece of `line` that has its first match, `first`.
    ///
    /// The line without the blanks at its ends, but for those that match. A match that ends behind character 40 has 20
    /// characters before it, with `...` in front of them.
    fn around(first: &Range<usize>, line: &'a str) -> Piece<'a> {
        let first_shown = first.start.min(line.len() - line.trim_start().len());
        let last_shown = first.end.max(line.trim_end().len());
        let is_in_sight = line[first_shown..first.end].chars().count() <= IN_SIGHT;
        let start = if is_in_sight {
            first_shown
        } else {
            let before = line[first_shown..first.start].char_indices().rev();
            let shown_before = before.take(BEFORE_THE_MATCH).last();
            first_shown + shown_before.map_or(0, |(byte, _)| byte)
        };
        let cut_off = if start > first_shown { CUT_OFF } else { "" };
        let from_the_start = &line[start..last_shown];
        let end = from_the_start
            .char_indices()
            .nth(LONGEST_PIECE - cut_off.len());
        Piece {
            cut_off,
            text: end.map_or(from_the_start, |(end, _)| &from_the_start[..end]),
        }
    }

    /// Where the matches are in what is shown.
    fn marks(&self, sought: &Sought) -> Vec<Range<usize>> {
        let behind = self.cut_off.len();
        sought
            .stretches_in(self.text)
            .map(|stretch| behind + stretch.start..behind + stretch.end)
            .collect()
    }

    /// A tab and a blank are both one byte, so the marks stay where they are.
    fn shown(&self) -> String {
        format!("{}{}", self.cut_off, self.text.replace('\t', " "))
    }
}

/// The first rows of the repository, gathered from its files in any order.
///
/// With 150 rows of the file at place 7, and then 60 of the one at place 3, all that is needed is known: no row of a file
/// behind place 7 can be among the first 200.
#[derive(Default)]
pub struct FirstRows {
    /// The rows of each file that has any, by its place.
    of_files: BTreeMap<usize, Vec<FoundRow>>,
    last_file_needed: Option<usize>,
}

impl FirstRows {
    /// With the `rows` of the file at `place`: its first 201 at most.
    pub fn with(self, place: usize, rows: Vec<FoundRow>) -> FirstRows {
        let mut of_files = self.of_files;
        of_files.insert(place, rows);
        let last_file_needed = place_with_one_row_too_many(&of_files);
        if let Some(last) = last_file_needed {
            of_files.split_off(&(last + 1));
        }
        FirstRows {
            of_files,
            last_file_needed,
        }
    }

    /// Whether the rows of the file at `place` may be among the first, or say that there are more.
    pub fn needs(&self, place: usize) -> bool {
        self.last_file_needed.is_none_or(|last| place <= last)
    }

    /// The first 200 rows, in the order of the files and of their lines, and whether there are more.
    pub fn into_rows(self) -> (Vec<FoundRow>, Rest) {
        let mut rows: Vec<FoundRow> = self.of_files.into_values().flatten().collect();
        let rest = Rest::of(rows.len(), MOST_LINES);
        rows.truncate(MOST_LINES);
        (rows, rest)
    }
}

/// The place of the file that has the row 201, which says that there are more than 200. No row behind that file is needed.
fn place_with_one_row_too_many(of_files: &BTreeMap<usize, Vec<FoundRow>>) -> Option<usize> {
    let mut count = 0;
    let mut files = of_files.iter();
    files.find_map(|(place, rows)| {
        count += rows.len();
        (count > MOST_LINES).then_some(*place)
    })
}
