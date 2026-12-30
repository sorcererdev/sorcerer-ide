//! The panel of what agents changed and no person has reviewed: its rows as the person reads them, the cursor on one of
//! them, and what a key on it is for.

use std::collections::{BTreeMap, BTreeSet};
use std::iter::once;

use sorcerer_ide::protocol::messages::{WireAgent, WireReviewGroup, WireReviewRow, WireRowIs};
use sorcerer_ide::protocol::messages::{WireHunk, WireRowSeen};

use crate::actions::action::RowStep;
use crate::frame::{Panel, PanelRow, PanelRowIs};
use crate::local_time::LocalTime;
use crate::question::Question;
use crate::review_rows::{
    Columns, NamesOfSeveral, Widths, about_the_agent_text, agents_text, count_text,
};
use crate::review_step::{Decision, are_the_same_row};
use crate::scroll::Scroll;

const NOTHING_HERE: &str = "nothing here";
const THE_CODE_CHANGED: &str = "the code changed since: g reads it again";
const THIS_ONE_CHANGED: &str = "this one changed since it was read: g reads it again";
const THESE_CHANGED: &str = "these changed since they were read: g reads them again";
const A_HEADER_HAS_NO_CODE: &str = "a header has no code to go to";

/// How many columns a tab of the code takes in a row. A row has no stops for one to go to.
const TAB: &str = "    ";

/// What agents changed, as a list that was read once. It stays as it was read, whatever the agents do meanwhile: only the
/// rows that the person's own keys took out go, those below a reject say the lines they are on then, and another reading
/// brings a new list. So a key acts on what the person
/// has read, and the core refuses it where that is not there any more.
///
/// With session 1 having changed `at` and `now` of version A the entries are the header of session 1 and a row for each
/// function, and the cursor is on the row of `at`.
pub(crate) struct ReviewPanel {
    /// Each header with the rows of its group behind it.
    entries: Vec<Entry>,
    /// The entry that the cursor is on. It is one that is shown, unless there is none at all.
    cursor: usize,
    widths: Widths,
    /// Where the window stands in the lines of the panel, below its title.
    scroll: Scroll,
    code: Code,
    /// The last change of each file that is in its rows, the person's own rejects too.
    changes: BTreeMap<String, u64>,
}

/// Whether the code is still that of the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Code {
    AsItWasRead,
    ChangedSince,
}

struct Entry {
    is: EntryIs,
    fold: Fold,
}

enum EntryIs {
    /// The agents of the rows behind it.
    Header {
        by: Vec<WireAgent>,
        /// Such as `session 2`.
        agents: String,
        /// Such as `  claude-code  14:05`.
        about: String,
    },
    Change {
        row: WireReviewRow,
        columns: Columns,
        standing: Standing,
    },
}

/// Whether what is below an entry is shown: the rows of a header, or the lines of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fold {
    Open,
    Closed,
}

/// Whether the core still has a row as it was read, as far as the person's keys have told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    AsItWasRead,
    Changed,
}

/// A line of the panel: an entry, or one of the lines below a row that is open.
struct Line<'a> {
    entry: usize,
    of_the_code: Option<LineOfTheCode<'a>>,
}

/// A line that went or came, and its number in the file.
#[derive(Clone, Copy)]
struct LineOfTheCode<'a> {
    sign: char,
    number: usize,
    text: &'a str,
}

/// What a key that accepts or rejects has to do.
pub(crate) enum ToDecide {
    /// These rows are to be decided now.
    Now(Vec<WireRowSeen>),
    /// The person is to be asked first.
    Ask(Question),
    /// There is nothing to decide, for this reason.
    Nothing(&'static str),
}

impl ReviewPanel {
    /// The panel on `groups`, as the core gave them. The cursor is on the first change.
    pub(crate) fn of(groups: Vec<WireReviewGroup>, time: LocalTime) -> ReviewPanel {
        let rows = || groups.iter().flat_map(|group| &group.rows);
        let names_of_several = NamesOfSeveral::among(rows());
        let changes = rows().map(|row| (row.file.clone(), row.change)).collect();
        let columns: Vec<Columns> = rows()
            .map(|row| Columns::of(row, &names_of_several))
            .collect();
        let widths = columns
            .iter()
            .fold(Widths::default(), |widths, one| widths.with(one));
        let mut columns = columns.into_iter();
        let entries = groups.into_iter().flat_map(|group| {
            let rows = group.rows.into_iter().zip(columns.by_ref());
            let rows: Vec<Entry> = rows
                .map(|(row, columns)| Entry::of_a_change(row, columns))
                .collect();
            once(Entry::of_the_agents(group.by, time)).chain(rows)
        });
        ReviewPanel {
            entries: entries.collect(),
            cursor: 1,
            widths,
            scroll: Scroll::default(),
            code: Code::AsItWasRead,
            changes,
        }
        .with_the_cursor_on_an_entry()
    }

    /// This panel, just read, in the place of the one `before`: what was open there is open, and the cursor is on the
    /// same row. Where that is not there any more it is on the one in its place.
    pub(crate) fn in_the_place_of(mut self, before: &ReviewPanel) -> ReviewPanel {
        for entry in &mut self.entries {
            if let Some(same) = before
                .entries
                .iter()
                .find(|other| other.is_of_the_same(entry))
            {
                entry.fold = same.fold;
            }
        }
        let had_it = before.entries.get(before.cursor);
        let same = had_it.and_then(|had| self.entries.iter().position(|it| it.is_of_the_same(had)));
        self.cursor = same.unwrap_or(before.cursor);
        self.scroll = before.scroll;
        self.with_the_cursor_on_an_entry()
    }

    /// The cursor on the entry that it is on, or on the last one before it that is shown.
    fn with_the_cursor_on_an_entry(mut self) -> ReviewPanel {
        let up_to_it = self.shown().take_while(|entry| *entry <= self.cursor);
        self.cursor = up_to_it.last().unwrap_or(0);
        self
    }

    // --- What is shown ---

    /// The entries that are shown: all but the rows of a header that is closed.
    fn shown(&self) -> impl Iterator<Item = usize> + use<> {
        let mut of_the_group = Fold::Open;
        let is_shown = move |entry: &Entry| match entry.is {
            EntryIs::Header { .. } => {
                of_the_group = entry.fold;
                true
            }
            EntryIs::Change { .. } => of_the_group == Fold::Open,
        };
        let shown: Vec<bool> = self.entries.iter().map(is_shown).collect();
        let entries = shown.into_iter().enumerate();
        entries.filter_map(|(entry, is_shown)| is_shown.then_some(entry))
    }

    fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.shown().flat_map(|entry| {
            let below = self.entries[entry].lines_below().map(Some);
            once(None)
                .chain(below)
                .map(move |of_the_code| Line { entry, of_the_code })
        })
    }

    /// The line of the panel that the entry with the cursor is on, counted from 0 below the title.
    fn line_of_the_cursor(&self) -> usize {
        let is_it = |line: Line| line.entry == self.cursor && line.of_the_code.is_none();
        self.lines().position(is_it).unwrap_or(0)
    }

    /// The panel as a window shows it.
    ///
    /// Where the lines of a long row go by, the row stands in the first line, over the one that is there. So the person
    /// sees what a key would act on.
    pub(crate) fn frame(&self) -> Panel {
        let first = self.scroll.top();
        let lines = self.lines().skip(first).take(self.scroll.rows_shown());
        let mut rows: Vec<PanelRow> = lines.map(|line| self.row_of(&line)).collect();
        let at = self.line_of_the_cursor();
        if let Some(over_it) = rows.first_mut().filter(|_| at < first) {
            let cursor = Line {
                entry: self.cursor,
                of_the_code: None,
            };
            *over_it = self.row_of(&cursor);
        }
        let cursor = at.saturating_sub(first);
        Panel {
            title: self.title(),
            cursor: (cursor < rows.len()).then_some(cursor),
            rows,
        }
    }

    /// `to review: 5 changes by 2 agents`, and behind it whether the code changed since.
    fn title(&self) -> String {
        let count = self.changes_left().count();
        let title = match count {
            0 => NOTHING_HERE.to_string(),
            _ => format!(
                "to review: {} by {}",
                count_text(count, "change"),
                count_text(self.count_of_agents(), "agent")
            ),
        };
        match self.code {
            Code::AsItWasRead => title,
            Code::ChangedSince => format!("{title}    {THE_CODE_CHANGED}"),
        }
    }

    fn changes_left(&self) -> impl Iterator<Item = &WireReviewRow> {
        self.entries.iter().filter_map(Entry::change)
    }

    /// Session 1 of an earlier run is another agent than session 1 of this one.
    fn count_of_agents(&self) -> usize {
        let of_an_entry = |entry: &Entry| match &entry.is {
            EntryIs::Header { by, .. } => by.clone(),
            EntryIs::Change { .. } => Vec::new(),
        };
        let agents = self.entries.iter().flat_map(of_an_entry);
        let which = |agent: WireAgent| {
            let earlier = (!agent.of_this_run).then_some(agent.first_change);
            (agent.session, earlier)
        };
        agents.map(which).collect::<BTreeSet<_>>().len()
    }

    fn row_of(&self, line: &Line) -> PanelRow {
        let entry = &self.entries[line.entry];
        match &line.of_the_code {
            None => entry.row(self.widths),
            Some(code) => code.row(entry.digits_of_its_numbers()),
        }
    }

    // --- The window over it ---

    /// Has the window show the panel on `height` rows, its title among them, of which something else has taken `taken`
    /// at the bottom. The cursor stays in sight.
    pub(crate) fn fit(&mut self, height: usize, taken: usize) {
        let total = self.lines().count();
        let below_the_title = height.saturating_sub(1);
        self.scroll = self
            .scroll
            .resized(below_the_title, total)
            .with_rows_taken(taken, total);
        if !self.has_the_cursor_in_sight() {
            self.show_the_cursor();
        }
    }

    /// Whether the row with the cursor is among those shown, or some of its lines are the first of them.
    fn has_the_cursor_in_sight(&self) -> bool {
        let first = self.scroll.top();
        let at = self.line_of_the_cursor();
        let is_among_its_lines = || {
            self.lines()
                .nth(first)
                .is_some_and(|line| line.entry == self.cursor)
        };
        self.scroll.shows(at) || (at < first && is_among_its_lines())
    }

    /// Moves the window by as little as shows the cursor, and with the first row of a group its header, if there is room.
    fn show_the_cursor(&mut self) {
        let at = self.line_of_the_cursor();
        let is_first_of_its_group =
            self.cursor == 1 || self.cursor > 0 && self.entries[self.cursor - 1].change().is_none();
        let from = at.saturating_sub(usize::from(is_first_of_its_group));
        self.scroll = self.scroll.showing(from..=at);
    }

    /// Moves the window by `rows`, down when positive. A cursor that is left behind goes to the row nearest to it that
    /// has a line in sight.
    pub(crate) fn scrolled(&mut self, rows: i32) {
        self.scroll = self.scroll.scrolled(rows, self.lines().count());
        if self.has_the_cursor_in_sight() {
            return;
        }
        let first = self.scroll.top();
        let last = first + self.scroll.rows_shown().saturating_sub(1);
        let nearest = if self.line_of_the_cursor() < first {
            first
        } else {
            last
        };
        let there = self.lines().nth(nearest).map(|line| line.entry);
        self.cursor = there.unwrap_or(self.cursor);
    }

    // --- Going over the rows ---

    pub(crate) fn go(&mut self, step: RowStep) {
        let half = i32::try_from(self.scroll.half_height()).unwrap_or(i32::MAX);
        match step {
            RowStep::Down => self.go_to(self.shown().find(|entry| *entry > self.cursor)),
            RowStep::Up => {
                let above = self.shown().take_while(|entry| *entry < self.cursor);
                self.go_to(above.last());
            }
            RowStep::HalfWindowDown => self.go_by_a_half_window(half, self.shown().last()),
            RowStep::HalfWindowUp => self.go_by_a_half_window(-half, self.shown().next()),
        }
    }

    fn go_to(&mut self, entry: Option<usize>) {
        if let Some(entry) = entry {
            self.cursor = entry;
            self.show_the_cursor();
        }
    }

    /// Moves the window by `rows`. Where it stands at that end already the cursor goes to the entry `at_the_end`.
    fn go_by_a_half_window(&mut self, rows: i32, at_the_end: Option<usize>) {
        let before = self.scroll.top();
        self.scrolled(rows);
        if self.scroll.top() == before {
            self.go_to(at_the_end);
        }
    }

    /// Opens what is below the entry with the cursor, or closes it. As many of the lines of a row are in sight then as
    /// the window has room for.
    pub(crate) fn open_or_close(&mut self) {
        let Some(entry) = self.entries.get_mut(self.cursor) else {
            return;
        };
        entry.fold = match entry.fold {
            Fold::Open => Fold::Closed,
            Fold::Closed => Fold::Open,
        };
        let below = entry.lines_below().count();
        let at = self.line_of_the_cursor();
        let room = self.scroll.rows_shown().saturating_sub(1);
        self.scroll = self
            .scroll
            .within(self.lines().count())
            .showing(at..=at + below.min(room));
    }

    // --- What a key on a row is for ---

    /// What is to be done to have what is at the cursor accepted or rejected. A header stands for every row below it, and
    /// is asked about first. So is a new file that would be deleted, as nothing brings it back. A row that has changed since
    /// it was read is no part of it.
    pub(crate) fn to_decide(&self, decision: Decision) -> ToDecide {
        let Some(entry) = self.entries.get(self.cursor) else {
            return ToDecide::Nothing(NOTHING_HERE);
        };
        match &entry.is {
            EntryIs::Change {
                standing: Standing::Changed,
                ..
            } => ToDecide::Nothing(THIS_ONE_CHANGED),
            EntryIs::Change { row, .. }
                if decision == Decision::Reject && row.what == WireRowIs::NewFile =>
            {
                ToDecide::Ask(Question::about_a_new_file(row))
            }
            EntryIs::Change { row, .. } => ToDecide::Now(vec![row.as_seen()]),
            EntryIs::Header { agents, .. } => {
                let rows = self.rows_below_the_cursor();
                if rows.is_empty() {
                    return ToDecide::Nothing(THESE_CHANGED);
                }
                ToDecide::Ask(Question::about_the_rows_of(agents, decision, &rows))
            }
        }
    }

    /// The rows of the header with the cursor that are as they were read.
    fn rows_below_the_cursor(&self) -> Vec<&WireReviewRow> {
        let behind = self.entries.iter().skip(self.cursor + 1);
        let of_the_group = behind.take_while(|entry| entry.change().is_some());
        let is_as_read = |entry: &&Entry| {
            matches!(
                entry.is,
                EntryIs::Change {
                    standing: Standing::AsItWasRead,
                    ..
                }
            )
        };
        of_the_group
            .filter(is_as_read)
            .filter_map(Entry::change)
            .collect()
    }

    /// The row whose code the person wants to see, or why there is none.
    pub(crate) fn row_to_go_to(&self) -> Result<WireReviewRow, String> {
        let Some(entry) = self.entries.get(self.cursor) else {
            return Err(NOTHING_HERE.to_string());
        };
        match entry.change() {
            None => Err(A_HEADER_HAS_NO_CODE.to_string()),
            Some(row) if row.what == WireRowIs::DeletedFile => {
                Err(format!("{} is deleted", row.file))
            }
            Some(row) => Ok(row.clone()),
        }
    }

    // --- What became of the rows ---

    /// Takes the rows `done` out, which a key of the person has decided, and gives their files. A header with no row left
    /// goes too. The cursor goes to the next entry of its kind, a change or a header, or to the last one before it where
    /// there is none: so a second key is never for a whole group when the first was for a row.
    pub(crate) fn take_out(&mut self, decision: Decision, done: &[WireRowSeen]) -> Vec<String> {
        let goes = |entry: &Entry| {
            entry
                .change()
                .is_some_and(|row| done.contains(&row.as_seen()))
        };
        let went: Vec<WireReviewRow> = self
            .changes_left()
            .filter(|row| done.contains(&row.as_seen()))
            .cloned()
            .collect();
        let stays = self.which_stay(goes);
        self.cursor = self.cursor_among(&stays);
        let mut stays = stays.into_iter();
        self.entries.retain(|_| stays.next().unwrap_or(true));
        if decision == Decision::Reject {
            self.count_the_changes_of_a_reject(&went);
            self.move_the_rows_with_a_reject(&went);
        }
        let files: BTreeSet<String> = went.into_iter().map(|row| row.file).collect();
        files.into_iter().collect()
    }

    /// The old lines are back in the place of the new ones, so the rows below them in the file are on other lines now:
    /// where one line stood for three, `33` is `35`.
    fn move_the_rows_with_a_reject(&mut self, went: &[WireReviewRow]) {
        for entry in &mut self.entries {
            if let EntryIs::Change { row, columns, .. } = &mut entry.is {
                let of_the_file = went.iter().filter(|other| other.file == row.file);
                let hunks: Vec<&WireHunk> = of_the_file.flat_map(|other| &other.hunks).collect();
                move_with(row, &hunks);
                columns.take_the_lines_of(row);
                self.widths = self.widths.with(columns);
            }
        }
    }

    /// A reject is news to nobody here: its own change of each file counts as one that is in the rows. All the rows of
    /// one key are one change of a file.
    fn count_the_changes_of_a_reject(&mut self, went: &[WireReviewRow]) {
        let by_file: BTreeMap<&String, Rejected> = went
            .iter()
            .map(|row| (&row.file, Rejected::by_a_reject_of(row)))
            .collect();
        for (file, rejected) in by_file {
            match rejected {
                Rejected::Lines => *self.changes.entry(file.clone()).or_default() += 1,
                // The core may say once more what was in it, and says then that nothing is left.
                Rejected::FileThatGoes => {}
                Rejected::FileThatComes => {
                    self.changes.remove(file);
                }
            }
        }
    }

    /// Which entries are left once those that `goes` names have gone.
    fn which_stay(&self, goes: impl Fn(&Entry) -> bool) -> Vec<bool> {
        let mut has_a_row_behind = false;
        let stays = |entry: &Entry| match entry.is {
            EntryIs::Change { .. } => {
                let stays = !goes(entry);
                has_a_row_behind |= stays;
                stays
            }
            EntryIs::Header { .. } => std::mem::take(&mut has_a_row_behind),
        };
        let mut from_the_last: Vec<bool> = self.entries.iter().rev().map(stays).collect();
        from_the_last.reverse();
        from_the_last
    }

    /// Where the cursor is among the entries that stay.
    fn cursor_among(&self, stays: &[bool]) -> usize {
        let Some(at_the_cursor) = self.entries.get(self.cursor) else {
            return 0;
        };
        let left: Vec<usize> = self.shown().filter(|entry| stays[*entry]).collect();
        let is_of_its_kind = |entry: &&usize| {
            self.entries[**entry].change().is_some() == at_the_cursor.change().is_some()
        };
        let mut of_its_kind = left.iter().filter(is_of_its_kind);
        let next = of_its_kind.clone().find(|entry| **entry >= self.cursor);
        let entry = next.or(of_its_kind.next_back()).or(left.first());
        entry.map_or(0, |entry| {
            stays[..*entry].iter().filter(|stays| **stays).count()
        })
    }

    /// Marks `rows`, which the core has not any more as they were read.
    pub(crate) fn mark_as_changed(&mut self, rows: &[WireRowSeen]) {
        for entry in &mut self.entries {
            if let EntryIs::Change { row, standing, .. } = &mut entry.is
                && rows.contains(&row.as_seen())
            {
                *standing = Standing::Changed;
            }
        }
    }

    /// The same for the row with the cursor.
    pub(crate) fn mark_the_row_at_the_cursor(&mut self) {
        let row = self.entries.get(self.cursor).and_then(Entry::change);
        if let Some(seen) = row.map(WireReviewRow::as_seen) {
            self.mark_as_changed(&[seen]);
        }
    }

    // --- What others do meanwhile ---

    /// The core told what is to review in `file` after its change number `change`: `what` is left there. It is no news
    /// when that change is in the rows, as after an accept, or is the person's own reject. Once the core has said that
    /// nothing is left in a file with no row, all that it says of it later is news: a deleted file that is made again
    /// counts its changes from the first.
    pub(crate) fn hear_of(&mut self, file: &str, change: u64, what: Left) {
        let has_a_row = self.changes_left().any(|row| row.file == file);
        if what == Left::Nothing && !has_a_row {
            self.changes.remove(file);
        } else if self.changes.get(file).is_none_or(|last| change > *last) {
            self.is_not_sure_of_the_code();
        }
    }

    /// The code may have changed since, as nobody can tell while there is no connection.
    pub(crate) fn is_not_sure_of_the_code(&mut self) {
        self.code = Code::ChangedSince;
    }
}

/// What a reject does for a row: old lines are typed into a file that stays, or a whole file goes, comes or has its old
/// path again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rejected {
    Lines,
    /// A new file is deleted.
    FileThatGoes,
    /// A deleted file is there again, or a renamed one is at its old path.
    FileThatComes,
}

impl Rejected {
    fn by_a_reject_of(row: &WireReviewRow) -> Rejected {
        match row.what {
            WireRowIs::Definition { .. } | WireRowIs::RestOfFile => Rejected::Lines,
            WireRowIs::NewFile => Rejected::FileThatGoes,
            WireRowIs::DeletedFile | WireRowIs::Renamed { .. } => Rejected::FileThatComes,
        }
    }
}

/// Moves `row` as its lines move when `rejected`, hunks of the same file, have their old lines again. What a hunk stood
/// in grows or shrinks by it, and what is below it moves.
fn move_with(row: &mut WireReviewRow, rejected: &[&WireHunk]) {
    let end_of = |hunk: &WireHunk| hunk.first_line + hunk.new.len();
    let (first, last) = row.lines;
    row.lines = (
        moved_by(first, rejected, |hunk| end_of(hunk) <= first),
        moved_by(last, rejected, |hunk| hunk.first_line <= last),
    );
    for hunk in &mut row.hunks {
        let first = hunk.first_line;
        hunk.first_line = moved_by(first, rejected, |other| end_of(other) <= first);
    }
}

/// Where line `line` is once those of `rejected` that are `above` it have their old lines again.
fn moved_by(line: usize, rejected: &[&WireHunk], above: impl Fn(&WireHunk) -> bool) -> usize {
    let above = rejected.iter().filter(|hunk| above(hunk));
    let (old, new) = above.fold((0, 0), |(old, new), hunk| {
        (old + hunk.old.len(), new + hunk.new.len())
    });
    (line + old).saturating_sub(new)
}

/// Whether anything is left to review in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Left {
    Nothing,
    Something,
}

impl Entry {
    fn of_the_agents(by: Vec<WireAgent>, time: LocalTime) -> Entry {
        Entry {
            is: EntryIs::Header {
                agents: agents_text(&by, time),
                about: about_the_agent_text(&by, time),
                by,
            },
            fold: Fold::Open,
        }
    }

    fn of_a_change(row: WireReviewRow, columns: Columns) -> Entry {
        Entry {
            is: EntryIs::Change {
                row,
                columns,
                standing: Standing::AsItWasRead,
            },
            fold: Fold::Closed,
        }
    }

    fn change(&self) -> Option<&WireReviewRow> {
        match &self.is {
            EntryIs::Header { .. } => None,
            EntryIs::Change { row, .. } => Some(row),
        }
    }

    /// Whether `other`, of another reading, is of the same agents, or is the same row.
    fn is_of_the_same(&self, other: &Entry) -> bool {
        match (&self.is, &other.is) {
            (EntryIs::Header { agents, .. }, EntryIs::Header { agents: others, .. }) => {
                agents == others
            }
            (EntryIs::Change { row, .. }, EntryIs::Change { row: other, .. }) => {
                are_the_same_row(row, other)
            }
            _ => false,
        }
    }

    /// The lines of the code below a row that is open: for each hunk its old ones and then its new ones.
    fn lines_below(&self) -> impl Iterator<Item = LineOfTheCode<'_>> {
        let open = self.change().filter(|_| self.fold == Fold::Open);
        let hunks = open.into_iter().flat_map(|row| &row.hunks);
        hunks.flat_map(|hunk| lines_of(hunk, '-', &hunk.old).chain(lines_of(hunk, '+', &hunk.new)))
    }

    /// How many digits the largest number of its lines has.
    fn digits_of_its_numbers(&self) -> usize {
        let hunks = self.change().map_or(&[][..], |row| &row.hunks);
        let last = |hunk: &WireHunk| hunk.first_line + hunk.old.len().max(hunk.new.len());
        let largest = hunks.iter().map(|hunk| last(hunk) - 1).max();
        largest.unwrap_or(0).to_string().len()
    }

    /// The row of the entry. A row with nothing below it to be opened has no mark.
    fn row(&self, widths: Widths) -> PanelRow {
        let mark = match self.fold {
            Fold::Open => '▾',
            Fold::Closed => '▸',
        };
        match &self.is {
            EntryIs::Header { agents, about, .. } => PanelRow {
                text: format!("{mark} {agents}{about}"),
                is: PanelRowIs::Header,
            },
            EntryIs::Change {
                row,
                columns,
                standing,
            } => {
                let mark = if row.hunks.is_empty() { ' ' } else { mark };
                let (columns, is) = match standing {
                    Standing::AsItWasRead => (columns.text(widths), PanelRowIs::Change),
                    Standing::Changed => {
                        (columns.text_once_changed(widths), PanelRowIs::ChangedSince)
                    }
                };
                PanelRow {
                    text: format!("    {mark} {columns}"),
                    is,
                }
            }
        }
    }
}

/// `lines` of `hunk`, numbered from its first line on. An old line has the number of the place where it stood.
fn lines_of<'a>(
    hunk: &WireHunk,
    sign: char,
    lines: &'a [String],
) -> impl Iterator<Item = LineOfTheCode<'a>> + use<'a> {
    let numbered = (hunk.first_line..).zip(lines);
    numbered.map(move |(number, text)| LineOfTheCode { sign, number, text })
}

impl LineOfTheCode<'_> {
    /// `        29 -     pub fn at(time: SystemTime) -> Self {`, with `digits` places for the number.
    fn row(&self, digits: usize) -> PanelRow {
        let text = self.text.trim_end_matches(['\r', '\n']).replace('\t', TAB);
        PanelRow {
            text: format!("        {:>digits$} {} {text}", self.number, self.sign),
            is: match self.sign {
                '-' => PanelRowIs::OldLine,
                _ => PanelRowIs::NewLine,
            },
        }
    }
}
