//! The list of the lines of the document that have every word that is typed.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::choosing::{CHOICE_ROWS, last_part, shown_around};
use crate::frame::{Choice, ChoiceIs, Choices};
use crate::selections::matches::Sought;
use crate::selections::position::Position;
use crate::selections::text::{DocumentText, Line};

/// The words that a line is to have, in any order, each by its own case. For `Self time` the line `self.time` is
/// not one, as the capital counts, and `time: Self` is.
pub(crate) struct Words(Vec<Sought>);

impl Words {
    pub(crate) fn of(typed: &str) -> Words {
        Words(typed.split_whitespace().filter_map(Sought::of).collect())
    }

    /// Where the cursor goes on `line`: to the first word that was typed, or with nothing typed to the first
    /// character that is no blank. `None` where the line has not every word, or nothing but blanks.
    pub(crate) fn place_on(&self, line: &Line) -> Option<Position> {
        let has = |word: &Sought| word.first_in(line.drawn_text()).is_some();
        if !line.has_text() || !self.0.iter().all(has) {
            return None;
        }
        let first = self.0.first();
        let of_the_first = first.and_then(|word| word.first_in(line.drawn_text()));
        Some(
            line.at(of_the_first.map_or(line.first_non_blank(), |found| line.edge() + found.start)),
        )
    }
}

/// The lines of the list around the chosen one, by their numbers in the document: enough of them to fill the rows
/// that a list has, and no more, so that a letter costs no search of the whole document but where few lines match.
pub(crate) struct LinesAround {
    /// In the order of the document.
    numbers: Vec<usize>,
    /// Which of `numbers` is chosen. `None` only where there are none.
    chosen: Option<usize>,
}

impl LinesAround {
    /// The lines of `text` with all of `words` around the line of `from`. That line is chosen or the first one
    /// below it, and where there is none the last one above.
    pub(crate) fn of(words: &Words, text: &DocumentText, from: Option<Position>) -> LinesAround {
        let from = from.and_then(|from| text.number_of_line_at(from));
        let from = from.unwrap_or(0);
        let is_one = |number: &usize| {
            let line = text.line(*number);
            line.is_some_and(|line| words.place_on(&line).is_some())
        };
        let above = (0..from).rev().filter(is_one).take(CHOICE_ROWS);
        let mut numbers: Vec<usize> = above.collect();
        numbers.reverse();
        let first_below = numbers.len();
        numbers.extend((from..text.line_count()).filter(is_one).take(CHOICE_ROWS));
        let last = numbers.len().checked_sub(1);
        LinesAround {
            chosen: last.map(|last| first_below.min(last)),
            numbers,
        }
    }

    /// The number of the chosen line.
    pub(crate) fn chosen(&self) -> Option<usize> {
        self.numbers.get(self.chosen?).copied()
    }

    /// The line after the chosen one, or the chosen one where that is the last.
    pub(crate) fn next(&self) -> Option<usize> {
        let next = self.numbers.get(self.chosen? + 1).copied();
        next.or(self.chosen())
    }

    /// The line before the chosen one, or the chosen one where that is the first.
    pub(crate) fn previous(&self) -> Option<usize> {
        self.numbers.get(self.chosen?.saturating_sub(1)).copied()
    }

    /// What the window shows of the list, `text` being that of `blocks`.
    pub(crate) fn choices(&self, text: &DocumentText, blocks: &[WireBlock]) -> Choices {
        let shown = shown_around(self.chosen.unwrap_or(0), self.numbers.len());
        let rows: Vec<RowOfALine> = self.numbers[shown.clone()]
            .iter()
            .filter_map(|number| RowOfALine::of(*number, text, blocks))
            .collect();
        let widest = |width: fn(&RowOfALine) -> usize| rows.iter().map(width).max().unwrap_or(0);
        let widths = (
            widest(|row| row.file.chars().count()),
            widest(|row| row.line.to_string().len()),
        );
        let choice = |(place, row): (usize, &RowOfALine)| Choice {
            text: row.text(widths),
            is: if self.chosen == Some(place) {
                ChoiceIs::Chosen
            } else {
                ChoiceIs::ToChoose
            },
            marks: Vec::new(),
        };
        Choices {
            label: "lines: ".to_string(),
            rows: shown.zip(&rows).map(choice).collect(),
        }
    }
}

/// One line as the list shows it.
struct RowOfALine<'a> {
    /// The file's own name, such as `fixed_clock.rs`.
    file: &'a str,
    /// The number of the line in the file.
    line: usize,
    drawn: String,
}

impl<'a> RowOfALine<'a> {
    fn of(number: usize, text: &DocumentText, blocks: &'a [WireBlock]) -> Option<RowOfALine<'a>> {
        let line = text.line(number)?;
        let of_the_line = line.at(line.edge()).block;
        let block = blocks.iter().find(|block| block.number == of_the_line)?;
        let first = text.lines_of_the_block(of_the_line)?.start;
        Some(RowOfALine {
            file: last_part(&block.file),
            line: block.lines.0 + number - first,
            // The list has no stops for a tab to go to.
            drawn: line.drawn_text().trim().replace('\t', " "),
        })
    }

    /// `fixed_clock.rs  36    self.time`, with the file and the number as wide as `widths` says.
    fn text(&self, widths: (usize, usize)) -> String {
        let (file, line) = widths;
        format!(
            "{:file$}  {:>line$}    {}",
            self.file, self.line, self.drawn
        )
    }
}
