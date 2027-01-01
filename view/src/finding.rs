//! The list in which a person finds a definition or a file of the whole repository by a few of its letters, or a line by a
//! text in it. The core looks for them: here are the rows it gave last, the line that they are of, and which of them is
//! chosen.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireFound, WireFoundLine, WireWhat};
use unicode_width::UnicodeWidthStr;

use crate::choosing::shown_around;
use crate::columns::{Cut, cut_at_the_end, cut_in_the_middle};
use crate::core_wait::Waited;
use crate::frame::{Choice, ChoiceIs, Choices};
use crate::star::STAR;

/// The most columns of a name in the list. One that is longer is cut there, with dots behind it, so that what follows it
/// stays in sight.
const NAME_COLUMNS: usize = 40;

/// The same for the name of what is around a line, which leaves the room to the line itself.
const NAME_COLUMNS_BEFORE_A_LINE: usize = 24;

/// The most columns of the path that a line is in. One that is longer has its middle cut out, as its file's name is at the
/// end.
const PATH_COLUMNS: usize = 40;

/// Shown behind a star while the core reads the repository for the first time, once that takes long.
const READING: &str = "reading the repository";

/// Shown below the 200 lines that the core gives at most, where it has found more.
const MORE_LINES: &str = "there are more: type more of the text";

/// Shown where the whole repository was searched for a text.
const NO_LINE: &str = "no line has it";

/// The list. The rows follow from the prompt's line, but the core has to be asked for them: while they are of another
/// line than the one that is typed, they are due.
///
/// With `now` typed fast, the core is asked for `n` first. Its rows are shown when they come, and are due, as the line is
/// `now` by then. So it is asked for `now` next, and never for `no`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    what: WireWhat,
    /// The best first, and lines in the order of the files and of their lines.
    rows: Vec<WireFound>,
    /// `None` until the first have come.
    rows_are_of: Option<Searched>,
    /// The place of the row that is chosen. `None` where there is no row, while the core still reads the repository, as a
    /// better one may come, and where the chosen one went. A key may choose one then.
    chosen: Option<usize>,
    /// Whether the core had read the whole repository. It is taken to have until it says that it had not.
    repository: Repository,
    /// Whether the core has found more than `rows`.
    rest: Rest,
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
pub(crate) enum Repository {
    IsRead,
    IsStillRead,
}

/// What the core has found beside the rows that it gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    Nothing,
    LeftOut,
    /// It refused to search.
    NotSearched,
}

/// What the core has found by `line`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WhatWasFound {
    pub(crate) line: String,
    /// The best first, and lines in the order of the files and of their lines.
    pub(crate) rows: Vec<WireFound>,
    pub(crate) repository: Repository,
    pub(crate) rest: Rest,
}

impl WhatWasFound {
    /// With these `rows`. `complete` and `more` are as the core says them.
    pub(crate) fn by(
        line: String,
        rows: Vec<WireFound>,
        complete: bool,
        more: bool,
    ) -> WhatWasFound {
        WhatWasFound {
            line,
            rows,
            repository: if complete {
                Repository::IsRead
            } else {
                Repository::IsStillRead
            },
            rest: if more { Rest::LeftOut } else { Rest::Nothing },
        }
    }

    /// The core refused to search for `line`, so there are no rows.
    pub(crate) fn nothing_as_refused(line: String) -> WhatWasFound {
        WhatWasFound {
            line,
            rows: Vec::new(),
            repository: Repository::IsRead,
            rest: Rest::NotSearched,
        }
    }
}

impl Finding {
    /// The list as it opens. Its rows are due.
    pub(crate) fn of(what: WireWhat) -> Finding {
        Finding {
            what,
            rows: Vec::new(),
            rows_are_of: None,
            chosen: None,
            repository: Repository::IsRead,
            rest: Rest::Nothing,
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

    /// Whether the rows are of `line`. Only then does a key take or choose one.
    pub(crate) fn is_of(&self, line: &str) -> bool {
        let searched = self.rows_are_of.as_ref();
        searched.is_some_and(|searched| searched.line == line)
    }

    /// With the rows that the core has `found`. For another line than before the first is chosen. Where only the
    /// repository is another, the chosen one stays chosen, wherever it is now. Where it went nothing is.
    ///
    /// While the repository is still read none is chosen, as a better one may still come: `narrow` is there for `now` before
    /// the core has read `now`.
    pub(crate) fn with_rows(self, found: WhatWasFound) -> Finding {
        let was_chosen = self.chosen.filter(|_| self.is_of(&found.line));
        let is_all_read = found.repository == Repository::IsRead;
        let chosen = match was_chosen {
            Some(place) => self.place_in(&found.rows, place),
            None if is_all_read && !found.rows.is_empty() => Some(0),
            None => None,
        };
        Finding {
            what: self.what,
            rows: found.rows,
            rows_are_of: Some(Searched {
                line: found.line,
                rows: Rows::AreInStep,
            }),
            chosen,
            repository: found.repository,
            rest: found.rest,
        }
    }

    /// Where the row at `place` is in `rows`. Two can look the same: of `new`, `new` the second is the second still
    /// where there are two again. Where their number is another nobody can say which of them it was, so it is `None`.
    fn place_in(&self, rows: &[WireFound], place: usize) -> Option<usize> {
        let before = places_of_those_like(&self.rows[place], &self.rows);
        let now = places_of_those_like(&self.rows[place], rows);
        let which = before.iter().position(|one| *one == place)?;
        (before.len() == now.len()).then(|| now[which])
    }

    /// The rows may be others by now, so the core is to be asked for them. Until others come these are shown, and taken.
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

    /// The next row is chosen. At the last one that is the same, and where nothing is chosen it is the first.
    pub(crate) fn next(self) -> Finding {
        let place = self.chosen.map_or(0, |place| place + 1);
        self.with_the_row_chosen(place)
    }

    /// The one before is chosen. At the first one that is the same, and where nothing is chosen it is the first.
    pub(crate) fn previous(self) -> Finding {
        let place = self.chosen.map_or(0, |place| place.saturating_sub(1));
        self.with_the_row_chosen(place)
    }

    /// The row at `place` is chosen, or the last where there is none so far down. Without rows nothing is.
    fn with_the_row_chosen(self, place: usize) -> Finding {
        let last = self.rows.len().checked_sub(1);
        Finding {
            chosen: last.map(|last| last.min(place)),
            ..self
        }
    }

    /// The row that is shown as chosen, which is the one that `enter` takes. `None` where nothing is.
    pub(crate) fn chosen(&self) -> Option<&WireFound> {
        self.rows.get(self.chosen?)
    }

    /// What the window shows of the list: the rows around the chosen one, and below them what there is to say, which is
    /// `said` or what the list says of itself. It has `waited` so for the core to have read the repository.
    pub(crate) fn choices(&self, said: Option<String>, waited: Waited) -> Choices {
        let said = said.map(Choice::that_says);
        Choices {
            label: self.label().to_string(),
            rows: self
                .rows_around_the_chosen()
                .into_iter()
                .chain(said.or_else(|| self.notice(waited)))
                .collect(),
        }
    }

    /// That the repository is still read, once that was waited for long. Of lines also that there are more than these, or that
    /// no line has the text.
    fn notice(&self, waited: Waited) -> Option<Choice> {
        if self.waits_for_the_repository() {
            return (waited == Waited::Long).then(row_of_the_reading);
        }
        let looked_for = self.rows_are_of.as_ref()?;
        let is_of_a_text = self.what == WireWhat::Lines && !looked_for.line.is_empty();
        let text = match self.rest {
            Rest::LeftOut if is_of_a_text => MORE_LINES,
            Rest::Nothing if is_of_a_text && self.rows.is_empty() => NO_LINE,
            _ => return None,
        };
        Some(Choice::that_says(text.to_string()))
    }

    /// Whether the core had not read the whole repository yet as it gave the rows. It tells once it has.
    pub(crate) fn waits_for_the_repository(&self) -> bool {
        self.repository == Repository::IsStillRead
    }

    fn label(&self) -> &'static str {
        match self.what {
            WireWhat::Definitions => "definitions: ",
            WireWhat::Files => "files: ",
            WireWhat::Lines => "in all files: ",
        }
    }

    fn rows_around_the_chosen(&self) -> Vec<Choice> {
        let shown = shown_around(self.chosen.unwrap_or(0), self.rows.len());
        let rows: Vec<DrawnRow> = self.rows[shown.clone()].iter().map(DrawnRow::of).collect();
        let widest = |width: fn(&DrawnRow) -> usize| rows.iter().map(width).max().unwrap_or(0);
        let widths = (
            widest(|row| row.first.text.width()),
            widest(|row| row.second.width()),
        );
        let rows = shown.zip(&rows);
        rows.map(|(place, row)| row.choice(widths, ChoiceIs::for_a_row(place, self.chosen)))
            .collect()
    }
}

/// `✦ reading the repository`.
fn row_of_the_reading() -> Choice {
    Choice {
        star: Some(0),
        ..Choice::that_says(format!("{STAR} {READING}"))
    }
}

/// The places in `rows` of those that look like `row`: the name, the word, the file and the text of the line are the same.
/// The number of a line does not count, as lines may have come above it.
fn places_of_those_like(row: &WireFound, rows: &[WireFound]) -> Vec<usize> {
    let looks = |row: &WireFound| {
        let line = row.line.as_ref().map(|line| line.piece.clone());
        (row.name.clone(), row.word.clone(), row.file.clone(), line)
    };
    let its_looks = looks(row);
    let looks_like_it = |place: &usize| looks(&rows[*place]) == its_looks;
    (0..rows.len()).filter(looks_like_it).collect()
}

/// One row as the list shows it, in three columns: `FixedClock::now  fn  src/platform/adapters/fixed_clock.rs`. A file has
/// its path alone. A line is `src/platform/adapters/fixed_clock.rs:36  FixedClock::now  self.time`.
struct DrawnRow<'a> {
    first: Cut,
    /// What matched in the first text as it was before it was cut.
    in_first: &'a [(usize, usize)],
    second: String,
    last: &'a str,
    in_last: &'a [(usize, usize)],
    /// It is a file that Git ignores.
    stands_back: bool,
}

impl<'a> DrawnRow<'a> {
    fn of(found: &'a WireFound) -> DrawnRow<'a> {
        match &found.line {
            Some(line) => DrawnRow::of_a_line(found, line),
            None => DrawnRow {
                first: cut_at_the_end(&found.name, NAME_COLUMNS),
                in_first: &found.in_name,
                second: found.word.clone(),
                last: &found.file,
                in_last: &found.in_file,
                stands_back: found.ignored,
            },
        }
    }

    /// Where the line is comes first, so a narrow window cuts the end of the line and never says less of that.
    fn of_a_line(found: &'a WireFound, line: &'a WireFoundLine) -> DrawnRow<'a> {
        let file = cut_in_the_middle(&found.file, PATH_COLUMNS);
        let place = format!("{file}:{}", line.number);
        DrawnRow {
            first: Cut {
                kept: place.len(),
                text: place,
            },
            in_first: &[],
            second: cut_at_the_end(&found.name, NAME_COLUMNS_BEFORE_A_LINE).text,
            last: &line.piece,
            in_last: &line.in_piece,
            stands_back: found.ignored,
        }
    }

    /// The row with its first two texts in columns of `widths`. What matched is marked, but for what was cut off the first.
    fn choice(&self, widths: (usize, usize), is: ChoiceIs) -> Choice {
        let before_the_last = column(&self.first.text, widths.0) + &column(&self.second, widths.1);
        let in_first = self.in_first.iter();
        let in_first = in_first.map(|(start, end)| *start..self.first.kept.min(*end));
        let in_last = self.in_last.iter();
        let in_last =
            in_last.map(|(start, end)| before_the_last.len() + start..before_the_last.len() + end);
        let marks: Vec<Range<usize>> = in_first
            .chain(in_last)
            .filter(|mark| !mark.is_empty())
            .collect();
        Choice {
            text: before_the_last + self.last,
            is,
            marks,
            stands_back: self.stands_back,
            star: None,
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
