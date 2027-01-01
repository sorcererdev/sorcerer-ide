//! The panel of the versions of a definition: what was read of them, the cursor on one of them, the one that is open, and
//! what is to be asked of the core for the next key.

use std::collections::VecDeque;

use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireHistory};
use unicode_width::UnicodeWidthStr;

use crate::actions::action::RowStep;
use crate::columns::cut_to_fit;
use crate::core_wait::Waited;
use crate::frame::{Panel, PanelRow, PanelRowIs};
use crate::history_rows::{
    VersionRow, now_text, row_that_says, row_that_waits, rows_of, rows_of_the_lines, title_text,
};
use crate::local_time::LocalTime;
use crate::scroll::Scroll;
use crate::star::STAR;

/// How many versions are asked for at first. `j` on the last one asks for ten times as many.
const VERSIONS_AT_FIRST: usize = 100;
/// The core gives no more than these.
const MOST_VERSIONS: usize = 1_000;

/// The title until the first answer has come, and before the reason where the core did not do what was asked for.
const TITLE: &str = "history";

/// What stands behind the title while the versions take long.
const STAR_BEHIND: &str = "  ✦";

/// Shown when the core answers with something else than was asked for, which it never does.
const NO_ANSWER_ABOUT_THE_HISTORY: &str = "the core did not say what the versions are";

/// The versions as a list that was read once. It stays as it was read, whatever is saved meanwhile: only a key of the person
/// reads it again or reads older ones.
///
/// It is open at once, and its rows come with the core's answer. What is pressed before that is kept here and done in its
/// turn, so `j tab` typed at once does what it does typed slowly. Only what brings a version back waits for the answer, as
/// what is typed behind that is for the code. Nothing else does: once the panel is
/// closed all of this is gone, and the answer is for nobody.
pub(crate) struct HistoryPanel {
    place: PlaceInTheCode,
    local_time: LocalTime,
    /// What the core is to say before the next step is taken.
    awaited: Option<Awaited>,
    /// How often something was asked for, by which the window knows one wait from the next.
    questions: u64,
    /// How long what is awaited has been waited for.
    waited: Waited,
    /// What was pressed meanwhile, the oldest first.
    steps: VecDeque<HistoryStep>,
    read: Option<VersionsRead>,
    /// Why the core did not do what was asked for last. It stands in the title.
    why_not: Option<String>,
    /// The row of the version that a key acts on.
    cursor: usize,
    open: Option<OpenVersion>,
    scroll: Scroll,
}

/// The byte of a block whose definition the person asks about, in the text that they saw then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaceInTheCode {
    pub(crate) document: String,
    pub(crate) block: u64,
    pub(crate) version: String,
    pub(crate) last_change: u64,
    pub(crate) finding: u64,
    pub(crate) byte: usize,
}

/// What a key or the wheel does here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryStep {
    Row(RowStep),
    /// Shows the text of the version at the cursor, or hides it.
    OpenOrClose,
    /// Reads the versions again, of what is at this place now.
    ReadAgain(PlaceInTheCode),
    Wheel(i32),
}

/// What became of the steps that waited for an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepsBehind {
    /// They were taken, up to one that asks for something again.
    AreTaken,
    /// The core did not give what was asked for, and they were for that.
    AreLetGo,
}

/// What there is to bring back at the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToBringBack {
    /// A version, with this question.
    Version(Request),
    /// The text that is in the code already.
    WhatIsThere,
    /// Nothing: there is no version.
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Awaited {
    /// The newest versions, so many at most.
    Versions { most: usize },
    /// The lines of the open version.
    Lines { id: String },
}

struct VersionsRead {
    /// What they are the versions of, and the core's word for the text that this had then.
    place: PlaceInTheCode,
    seen: String,
    title: String,
    /// The text in the buffer, where it is in no version.
    now: Option<PanelRow>,
    rows: Vec<VersionRow>,
    more: bool,
    /// How many were asked for.
    most: usize,
}

/// The one version whose text is shown.
struct OpenVersion {
    row: usize,
    id: String,
    /// What stands below its row: its lines, or why there are none. Until they come it is nothing, and a star once that
    /// takes long.
    below: Vec<PanelRow>,
}

impl HistoryPanel {
    /// The panel of what is at `place`, of which nothing is read yet.
    pub(crate) fn opening(place: PlaceInTheCode, local_time: LocalTime) -> HistoryPanel {
        let mut panel = HistoryPanel {
            place,
            local_time,
            awaited: None,
            questions: 0,
            waited: Waited::NotLong,
            steps: VecDeque::new(),
            read: None,
            why_not: None,
            cursor: 0,
            open: None,
            scroll: Scroll::default(),
        };
        panel.ask_for(Awaited::Versions {
            most: VERSIONS_AT_FIRST,
        });
        panel
    }

    // --- What the core is asked, and what it says ---

    /// What the core is to be asked, until it has answered.
    pub(crate) fn request(&self) -> Option<Request> {
        Some(match self.awaited.as_ref()? {
            Awaited::Versions { most } => self.place.request(*most),
            Awaited::Lines { id } => Request::VersionLines {
                version: id.clone(),
            },
        })
    }

    pub(crate) fn has_something_due(&self) -> bool {
        self.awaited.is_some()
    }

    /// Has the core asked for this. It is another question than all before it, and has not waited yet.
    fn ask_for(&mut self, awaited: Awaited) {
        self.awaited = Some(awaited);
        self.questions += 1;
        self.waited = Waited::NotLong;
    }

    /// The number of the question whose answer is awaited.
    pub(crate) fn question_awaited(&self) -> Option<u64> {
        self.awaited.as_ref().map(|_| self.questions)
    }

    /// What is awaited takes long. A star says so: behind the title for the versions, and below an open one for its lines.
    pub(crate) fn say_that_it_waits(&mut self) {
        self.waited = Waited::Long;
        if matches!(self.awaited, Some(Awaited::Lines { .. })) {
            self.show_below_the_open_one(vec![row_that_waits()]);
        }
    }

    /// Takes the answer, and then the steps that waited for it.
    pub(crate) fn take_the_answer(&mut self, reply: &Reply) -> StepsBehind {
        match (&self.awaited, reply) {
            (Some(Awaited::Versions { most }), Reply::Ok(Answer::History(history))) => {
                self.show_the_versions(history, *most);
            }
            (Some(Awaited::Lines { .. }), Reply::Ok(Answer::VersionLines { lines, more })) => {
                self.show_below_the_open_one(rows_of_the_lines(lines, *more));
            }
            (_, reply) => {
                let why = match reply {
                    Reply::Refused(refusal) => refusal.text.as_str(),
                    Reply::Ok(_) => NO_ANSWER_ABOUT_THE_HISTORY,
                };
                self.give_up(why);
                return StepsBehind::AreLetGo;
            }
        }
        self.awaited = None;
        self.take_the_steps();
        StepsBehind::AreTaken
    }

    /// Nothing comes of what is awaited, for the reason `why`. What was read stays, and what was pressed for the rest is
    /// let go. Where nothing is awaited all stays as it is.
    pub(crate) fn give_up(&mut self, why: &str) {
        match self.awaited.take() {
            Some(Awaited::Versions { .. }) => self.refuse(why),
            Some(Awaited::Lines { .. }) => self.show_below_the_open_one(vec![row_that_says(why)]),
            None => {}
        }
        self.steps.clear();
    }

    /// What was asked for is not done, and the title says `why`. The versions stay as they were read.
    pub(crate) fn refuse(&mut self, why: &str) {
        self.why_not = Some(why.to_string());
    }

    /// Shows `history` in the place of what was read before. The cursor stays on its version, that on its height of the
    /// window, and the open one stays open, as the text of a version is always the same.
    fn show_the_versions(&mut self, history: &WireHistory, most: usize) {
        let height = self.read.is_some().then(|| self.height_of_the_cursor());
        let at_the_cursor = self.version_at_the_cursor().map(|row| row.id.clone());
        let read = VersionsRead::of(history, self.place.clone(), most, self.local_time);
        let row_of = |id: &String| read.rows.iter().position(|row| row.id == *id);
        self.cursor = at_the_cursor.as_ref().and_then(row_of).unwrap_or(0);
        self.open = self.open.take().and_then(|open| {
            let row = row_of(&open.id)?;
            Some(OpenVersion { row, ..open })
        });
        self.read = Some(read);
        self.why_not = None;
        self.keep_the_cursor_at(height.unwrap_or(self.line_of_the_cursor()));
    }

    fn show_below_the_open_one(&mut self, below: Vec<PanelRow>) {
        if let Some(open) = &mut self.open {
            open.below = below;
        }
        self.show_what_is_open();
    }

    // --- What the keys and the wheel do ---

    /// Does `step`, behind those that wait for the core.
    pub(crate) fn take(&mut self, step: HistoryStep) {
        self.steps.push_back(step);
        self.take_the_steps();
    }

    fn take_the_steps(&mut self) {
        while self.awaited.is_none()
            && let Some(step) = self.steps.pop_front()
        {
            self.take_now(step);
        }
    }

    fn take_now(&mut self, step: HistoryStep) {
        match step {
            HistoryStep::Row(step) => self.go(step),
            HistoryStep::OpenOrClose => self.open_or_close(),
            HistoryStep::ReadAgain(place) => {
                self.place = place;
                self.why_not = None;
                let most = self.read.as_ref().map(|read| read.most);
                self.ask_for(Awaited::Versions {
                    most: most.unwrap_or(VERSIONS_AT_FIRST),
                });
            }
            HistoryStep::Wheel(rows) => self.scrolled(rows),
        }
    }

    fn go(&mut self, step: RowStep) {
        let half = i32::try_from(self.scroll.half_height()).unwrap_or(i32::MAX);
        let last = self.rows().len().saturating_sub(1);
        match step {
            RowStep::Down if self.cursor < last => self.go_to(self.cursor + 1),
            RowStep::Down => self.go_to_an_older_one(),
            RowStep::Up => self.go_to(self.cursor.saturating_sub(1)),
            RowStep::HalfWindowDown => self.go_by_a_half_window(half, last),
            RowStep::HalfWindowUp => self.go_by_a_half_window(-half, 0),
            RowStep::First => self.go_to(0),
            RowStep::Last => self.go_to(last),
        }
    }

    /// Below the last row that was read there may be others. They are read first, and then the cursor goes on.
    fn go_to_an_older_one(&mut self) {
        let Some(read) = &self.read else {
            return;
        };
        if read.more && read.most < MOST_VERSIONS {
            let most = (read.most * 10).min(MOST_VERSIONS);
            self.ask_for(Awaited::Versions { most });
            self.steps.push_front(HistoryStep::Row(RowStep::Down));
        }
    }

    fn go_to(&mut self, row: usize) {
        self.cursor = row;
        self.show_the_cursor();
    }

    /// Moves the window by `rows`. Where it stands at that end already the cursor goes to the version `at_the_end`.
    fn go_by_a_half_window(&mut self, rows: i32, at_the_end: usize) {
        let before = self.scroll.top();
        self.scrolled(rows);
        if self.scroll.top() == before {
            self.go_to(at_the_end);
        }
    }

    /// Opens the version with the cursor and closes the one before, or closes it. Its row stays where it is in the window.
    fn open_or_close(&mut self) {
        let height = self.height_of_the_cursor();
        let closed = self.open.take();
        let is_closed_now = closed.is_some_and(|open| open.row == self.cursor);
        let id = self.version_at_the_cursor().map(|row| row.id.clone());
        if let Some(id) = id.filter(|_| !is_closed_now) {
            self.ask_for(Awaited::Lines { id: id.clone() });
            self.open = Some(OpenVersion {
                row: self.cursor,
                id,
                below: Vec::new(),
            });
        }
        self.keep_the_cursor_at(height);
    }

    // --- The rows, counted as the window shows them below the title ---

    fn rows(&self) -> &[VersionRow] {
        self.read.as_ref().map_or(&[], |read| &read.rows)
    }

    fn version_at_the_cursor(&self) -> Option<&VersionRow> {
        self.rows().get(self.cursor)
    }

    /// What `enter` does on the version at the cursor, with the person's cursor in the code at `here` now. A text that has
    /// changed since the versions were read is for the core to judge, also on the row of what was there.
    pub(crate) fn to_bring_back(&self, here: Option<&PlaceInTheCode>) -> ToBringBack {
        let (Some(read), Some(version)) = (&self.read, self.version_at_the_cursor()) else {
            return ToBringBack::Nothing;
        };
        let is_as_it_was = here.is_some_and(|here| here.is_in_the_same_text_as(&read.place));
        if is_as_it_was && read.is_what_was_there(self.cursor) {
            ToBringBack::WhatIsThere
        } else {
            let request = read.place.request_to_bring_back(&read.seen, &version.id);
            ToBringBack::Version(request)
        }
    }

    /// How many lines there are above the versions: 1 where the text of now is in none of them.
    fn lines_of_now(&self) -> usize {
        let now = self.read.as_ref().and_then(|read| read.now.as_ref());
        usize::from(now.is_some())
    }

    fn count_of_lines(&self) -> usize {
        let below = self.open.as_ref().map_or(0, |open| open.below.len());
        self.lines_of_now() + self.rows().len() + below
    }

    fn line_of_the_cursor(&self) -> usize {
        let open_above = self.open.as_ref().filter(|open| open.row < self.cursor);
        let below = open_above.map_or(0, |open| open.below.len());
        self.lines_of_now() + self.cursor + below
    }

    fn line(&self, line: usize) -> Option<Line<'_>> {
        let read = self.read.as_ref()?;
        let Some(line) = line.checked_sub(self.lines_of_now()) else {
            return read.now.as_ref().map(Line::Now);
        };
        let behind_the_open_one = self
            .open
            .as_ref()
            .and_then(|open| Some((open, line.checked_sub(open.row + 1)?)));
        let row = match behind_the_open_one {
            Some((open, behind)) if behind < open.below.len() => {
                return Some(Line::Below {
                    row: open.row,
                    is: &open.below[behind],
                });
            }
            Some((open, _)) => line - open.below.len(),
            None => line,
        };
        (row < read.rows.len()).then_some(Line::Version(row))
    }

    // --- The window over them ---

    /// Has the window show the panel on `height` rows, its title among them, of which something else has taken `taken`
    /// at the bottom. The cursor stays in sight.
    pub(crate) fn fit(&mut self, height: usize, taken: usize) {
        let total = self.count_of_lines();
        self.scroll = self
            .scroll
            .resized(height.saturating_sub(1), total)
            .with_rows_taken(taken, total);
        if !self.has_the_cursor_in_sight() {
            self.show_the_cursor();
        }
    }

    /// Whether the row with the cursor is among those shown, or some of its lines are the first of them.
    fn has_the_cursor_in_sight(&self) -> bool {
        let (first, at) = (self.scroll.top(), self.line_of_the_cursor());
        let is_among_its_lines =
            || matches!(self.line(first), Some(Line::Below { row, .. }) if row == self.cursor);
        self.scroll.shows(at) || (at < first && is_among_its_lines())
    }

    /// Moves the window by as little as shows the cursor, and with the first version the row above it.
    fn show_the_cursor(&mut self) {
        let at = self.line_of_the_cursor();
        let from = if self.cursor == 0 { 0 } else { at };
        self.scroll = self.scroll.showing(from..=at);
    }

    /// How far down in the window the cursor is.
    fn height_of_the_cursor(&self) -> usize {
        self.line_of_the_cursor().saturating_sub(self.scroll.top())
    }

    /// Has the cursor so far down in the window, as other lines are above it now.
    fn keep_the_cursor_at(&mut self, height: usize) {
        let top = self.line_of_the_cursor().saturating_sub(height);
        self.scroll = self.scroll.beginning_at(top, self.count_of_lines());
        self.show_what_is_open();
    }

    /// Has as many lines of an open version at the cursor in sight as the window has room for.
    fn show_what_is_open(&mut self) {
        let at = self.line_of_the_cursor();
        let open = self.open.as_ref().filter(|open| open.row == self.cursor);
        let below = open.map_or(0, |open| open.below.len());
        let room = self.scroll.rows_shown().saturating_sub(1);
        self.scroll = self.scroll.within(self.count_of_lines());
        if below > 0 {
            self.scroll = self.scroll.showing(at..=at + below.min(room));
        }
    }

    /// Moves the window by `rows`, down when positive. A cursor that is left behind goes to the version nearest to it that
    /// has a line in sight.
    fn scrolled(&mut self, rows: i32) {
        self.scroll = self.scroll.scrolled(rows, self.count_of_lines());
        if self.has_the_cursor_in_sight() {
            return;
        }
        let first = self.scroll.top();
        let nearest = if self.line_of_the_cursor() < first {
            first
        } else {
            first + self.scroll.rows_shown().saturating_sub(1)
        };
        self.cursor = match self.line(nearest) {
            Some(Line::Version(row) | Line::Below { row, .. }) => row,
            Some(Line::Now(_)) | None => self.cursor,
        };
    }

    // --- What the window shows ---

    /// The panel as a window shows it that has room for so many `columns`. `None` where nobody has said how many.
    ///
    /// Where the lines of the open version go by, its row stands in the first line, over the one that is there. So the person
    /// sees what a key would act on.
    pub(crate) fn frame(&self, columns: Option<usize>) -> Panel {
        let first = self.scroll.top();
        let shown = first..first + self.scroll.rows_shown();
        let at = self.line_of_the_cursor();
        let rows = shown.map_while(|line| {
            let is_over_it = line == first && at < first;
            let line = if is_over_it {
                self.version_at_the_cursor()
                    .map(|_| Line::Version(self.cursor))
            } else {
                self.line(line)
            };
            line.map(|line| cut(self.row_of(&line), columns))
        });
        let rows: Vec<PanelRow> = rows.collect();
        let cursor = at.saturating_sub(first);
        let has_one = cursor < rows.len() && !self.rows().is_empty();
        let (title, title_star) = self.title_with_its_star(columns);
        Panel {
            title,
            title_star,
            cursor: has_one.then_some(cursor),
            rows,
        }
    }

    fn title(&self) -> String {
        match (&self.why_not, &self.read) {
            (Some(why), _) => format!("{TITLE}: {why}"),
            (None, Some(read)) if !self.is_read_anew_from_nothing() => read.title.clone(),
            (None, _) => TITLE.to_string(),
        }
    }

    /// The title cut to so many `columns`, and the byte where its star stands. It has one behind it once the versions take
    /// long, and that is in sight in a narrow window too: `history  ✦`.
    fn title_with_its_star(&self, columns: Option<usize>) -> (String, Option<usize>) {
        let waits_long = self.awaits_versions() && self.waited == Waited::Long;
        if !waits_long {
            return (cut_to(&self.title(), columns), None);
        }
        let for_the_title = columns.map(|columns| columns.saturating_sub(STAR_BEHIND.width()));
        let title = cut_to(&self.title(), for_the_title);
        let text = format!("{title}{STAR_BEHIND}");
        let star = text.rfind(STAR);
        (text, star)
    }

    /// Whether the last answer had no version and another one is awaited. Its reason may not hold any more.
    fn is_read_anew_from_nothing(&self) -> bool {
        self.awaits_versions() && self.rows().is_empty()
    }

    fn awaits_versions(&self) -> bool {
        matches!(self.awaited, Some(Awaited::Versions { .. }))
    }

    fn row_of(&self, line: &Line) -> PanelRow {
        match line {
            Line::Now(row) | Line::Below { is: row, .. } => (*row).clone(),
            Line::Version(row) => {
                let is_open = self.open.as_ref().is_some_and(|open| open.row == *row);
                let arrow = if is_open { '▾' } else { '▸' };
                PanelRow {
                    text: format!("  {arrow} {}", self.rows()[*row].text),
                    is: PanelRowIs::Change,
                    star: None,
                }
            }
        }
    }
}

/// One line of the panel below its title.
enum Line<'a> {
    Now(&'a PanelRow),
    /// The version of this row.
    Version(usize),
    /// A line below the open version, which is that of this row.
    Below {
        row: usize,
        is: &'a PanelRow,
    },
}

impl PlaceInTheCode {
    fn request(&self, most: usize) -> Request {
        Request::History {
            document: self.document.clone(),
            block: self.block,
            version: self.version.clone(),
            last_change: self.last_change,
            finding: self.finding,
            byte: self.byte,
            most,
        }
    }

    /// The question to bring the version `id` back in the place of the definition here, which was `seen` so.
    fn request_to_bring_back(&self, seen: &str, id: &str) -> Request {
        Request::BringBack {
            document: self.document.clone(),
            block: self.block,
            version: self.version.clone(),
            last_change: self.last_change,
            finding: self.finding,
            byte: self.byte,
            seen: seen.to_string(),
            id: id.to_string(),
        }
    }

    /// Whether `other` is in the same block, and nobody has changed its text between the two.
    fn is_in_the_same_text_as(&self, other: &PlaceInTheCode) -> bool {
        (self.block, self.last_change) == (other.block, other.last_change)
    }
}

impl VersionsRead {
    fn of(
        history: &WireHistory,
        place: PlaceInTheCode,
        most: usize,
        local_time: LocalTime,
    ) -> VersionsRead {
        VersionsRead {
            place,
            seen: history.seen.clone(),
            title: title_text(history),
            now: history.now.as_ref().map(|now| PanelRow {
                text: format!("    {}", now_text(now)),
                is: PanelRowIs::Header,
                star: None,
            }),
            rows: rows_of(history, local_time),
            more: history.more,
            most,
        }
    }

    /// Whether the version of this `row` is the text that was in the code as the versions were read: the newest, where no
    /// row above it has another text.
    fn is_what_was_there(&self, row: usize) -> bool {
        row == 0 && self.now.is_none()
    }
}

fn cut(row: PanelRow, columns: Option<usize>) -> PanelRow {
    PanelRow {
        text: cut_to(&row.text, columns),
        ..row
    }
}

fn cut_to(text: &str, columns: Option<usize>) -> String {
    columns.map_or_else(|| text.to_string(), |columns| cut_to_fit(text, columns))
}
