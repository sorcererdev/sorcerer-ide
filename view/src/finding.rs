//! The list in which a person finds a definition or a file of the whole repository by a few of its letters. The core
//! looks for them: here are the rows it gave last, the line that they are of, and which of them is chosen.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireFound, WireWhat};
use unicode_width::UnicodeWidthStr;

use crate::choosing::shown_around;
use crate::columns::{Cut, cut_at_the_end};
use crate::frame::{Choice, ChoiceIs, Choices};

/// The most columns of a name in the list. One that is longer is cut there, with dots behind it, so that what follows it
/// stays in sight.
const NAME_COLUMNS: usize = 40;

/// Shown until the core has read the repository once.
const READING: &str = "reading the repository";

/// The list. The rows follow from the prompt's line, but the core has to be asked for them: while they are of another
/// line than the one that is typed, they are due.
///
/// With `now` typed fast, the core is asked for `n` first. Its rows are shown when they come, and are due, as the line is
/// `now` by then. So it is asked for `now` next, and never for `no`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    what: WireWhat,
    /// The best first.
    rows: Vec<WireFound>,
    /// `None` until the first have come.
    rows_are_of: Option<Searched>,
    /// Which of the rows is chosen. 0 where there is none.
    chosen: usize,
    /// Whether the core had read the whole repository. It is taken to have until it says that it had not.
    repository: Repository,
}

/// What the rows were found by.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Searched {
    line: String,
    /// Whether they are still what the core would give.
    rows: Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rows {
    AreInStep,
    /// The repository is another since, or one of the rows was refused.
    MayBeOthers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repository {
    IsRead,
    IsStillRead,
}

impl Finding {
    /// The list as it opens. Its rows are due.
    pub(crate) fn of(what: WireWhat) -> Finding {
        Finding {
            what,
            rows: Vec::new(),
            rows_are_of: None,
            chosen: 0,
            repository: Repository::IsRead,
        }
    }

    pub(crate) fn what(&self) -> WireWhat {
        self.what
    }

    /// Whether the core is to be asked for the rows of `line`: these are of another one, or may be others by now.
    pub(crate) fn is_due_for(&self, line: &str) -> bool {
        let is_in_step = |searched: &Searched| searched.rows == Rows::AreInStep;
        !self.is_of(line) || !self.rows_are_of.as_ref().is_some_and(is_in_step)
    }

    fn is_of(&self, line: &str) -> bool {
        let searched = self.rows_are_of.as_ref();
        searched.is_some_and(|searched| searched.line == line)
    }

    /// With the `rows` that the core has found by `line`. For another line than before the first is chosen. Where only the
    /// repository is another, the chosen one stays chosen, wherever it is now.
    pub(crate) fn with_rows(self, line: String, rows: Vec<WireFound>, complete: bool) -> Finding {
        let chosen = if self.is_of(&line) {
            self.place_of_the_chosen_in(&rows).unwrap_or(0)
        } else {
            0
        };
        Finding {
            what: self.what,
            rows,
            rows_are_of: Some(Searched {
                line,
                rows: Rows::AreInStep,
            }),
            chosen,
            repository: if complete {
                Repository::IsRead
            } else {
                Repository::IsStillRead
            },
        }
    }

    /// Where the chosen row is in `rows`. Two can look the same: it is the one at the same place, if that is one of them.
    fn place_of_the_chosen_in(&self, rows: &[WireFound]) -> Option<usize> {
        let chosen = self.chosen()?;
        let looks_the_same = |place: &usize| {
            let row = rows.get(*place);
            row.is_some_and(|row| {
                (&row.file, &row.name, &row.word) == (&chosen.file, &chosen.name, &chosen.word)
            })
        };
        std::iter::once(self.chosen)
            .chain(0..rows.len())
            .find(looks_the_same)
    }

    /// The rows may be others by now, so they are due for every line.
    pub(crate) fn with_rows_in_doubt(self) -> Finding {
        let in_doubt = |searched: Searched| Searched {
            rows: Rows::MayBeOthers,
            ..searched
        };
        Finding {
            rows_are_of: self.rows_are_of.map(in_doubt),
            ..self
        }
    }

    /// The next row is chosen. At the last one that is the same.
    pub(crate) fn next(self) -> Finding {
        let last = self.rows.len().saturating_sub(1);
        Finding {
            chosen: last.min(self.chosen + 1),
            ..self
        }
    }

    /// The one before is chosen. At the first one that is the same.
    pub(crate) fn previous(self) -> Finding {
        Finding {
            chosen: self.chosen.saturating_sub(1),
            ..self
        }
    }

    /// The row that `enter` takes. `None` where there is none.
    pub(crate) fn chosen(&self) -> Option<&WireFound> {
        self.rows.get(self.chosen)
    }

    /// What the window shows of the list: the rows around the chosen one, and below them what there is to say, which is
    /// `said` or that the repository is still read.
    pub(crate) fn choices(&self, said: Option<String>) -> Choices {
        let is_still_read = self.repository == Repository::IsStillRead;
        let said = said.or(is_still_read.then(|| READING.to_string()));
        Choices {
            label: self.label().to_string(),
            rows: self
                .rows_around_the_chosen()
                .into_iter()
                .chain(said.map(Choice::that_says))
                .collect(),
        }
    }

    fn label(&self) -> &'static str {
        match self.what {
            WireWhat::Definitions => "definitions: ",
            WireWhat::Files => "files: ",
        }
    }

    fn rows_around_the_chosen(&self) -> Vec<Choice> {
        let shown = shown_around(self.chosen, self.rows.len());
        let rows: Vec<DrawnRow> = self.rows[shown.clone()].iter().map(DrawnRow::of).collect();
        let widest = |width: fn(&DrawnRow) -> usize| rows.iter().map(width).max().unwrap_or(0);
        let widths = (
            widest(|row| row.name.text.width()),
            widest(|row| row.word.width()),
        );
        let rows = shown.zip(&rows);
        rows.map(|(place, row)| row.choice(widths, ChoiceIs::for_a_row(place, self.chosen)))
            .collect()
    }
}

/// One row as the list shows it: `FixedClock::now  fn  src/platform/adapters/fixed_clock.rs`. A file has its path alone.
struct DrawnRow<'a> {
    name: Cut,
    word: &'a str,
    found: &'a WireFound,
}

impl DrawnRow<'_> {
    fn of(found: &WireFound) -> DrawnRow<'_> {
        DrawnRow {
            name: cut_at_the_end(&found.name, NAME_COLUMNS),
            word: &found.word,
            found,
        }
    }

    /// The row with its name and its word in columns of `widths`. The letters that matched are marked, but for those that
    /// were cut off the name.
    fn choice(&self, widths: (usize, usize), is: ChoiceIs) -> Choice {
        let before_the_file = column(&self.name.text, widths.0) + &column(self.word, widths.1);
        let in_name = self.found.in_name.iter();
        let in_name = in_name.map(|(start, end)| *start..self.name.kept.min(*end));
        let in_file = self.found.in_file.iter();
        let in_file =
            in_file.map(|(start, end)| before_the_file.len() + start..before_the_file.len() + end);
        let marks: Vec<Range<usize>> = in_name
            .chain(in_file)
            .filter(|mark| !mark.is_empty())
            .collect();
        Choice {
            text: before_the_file + &self.found.file,
            is,
            marks,
        }
    }
}

/// `text` with blanks behind it up to `width` columns, and two more before the next column. A column that no row has
/// takes no place.
fn column(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let blanks = " ".repeat(width.saturating_sub(text.width()) + 2);
    format!("{text}{blanks}")
}
