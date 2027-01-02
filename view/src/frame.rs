//! The frame: the rows a window of the view shows, as plain values for the window to paint.

use std::ops::Range;

use crate::color::colors::Color;
use crate::composition::Composition;
use crate::star::Star;
use crate::start_page::StartPage;
use crate::to_review::Margin;

/// A stretch of one line with one color. Its text has tabs already turned into spaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub color: Color,
}

/// One row of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// The blank row above every header but the first.
    Gap,
    /// The row above a block: `src/platform/adapters/fixed_clock.rs  lines 1-38`, with `  unsaved`
    /// and then `  lost` or `  unreadable: <reason>` added when they hold. After either of those comes what
    /// the block is, such as `  function_item fn now(&self) -> SystemTime {`, unless it is a whole file. A block with a role,
    /// as in the notes, begins with that in place of its file: `● question  answered 12-31 15:31`.
    Header {
        text: String,
        /// The byte of `text` where a star stands, while an agent is at work on the block.
        star: Option<usize>,
        /// Which agent brought the block and why, to stand two blanks behind the text: `task 1: reads the time`. It ends
        /// at the last column of the window. `None` for a block that a person added.
        brought: Option<String>,
        /// Whether the head of the first selection is in this block.
        has_the_cursor: bool,
        /// The number of the block. It is 0 for the answer that an agent still writes, which is no block yet.
        block: u64,
        /// That an agent works on the block now.
        at_work: Option<AtWork>,
    },
    /// One row of a line of a block. A line that fits the window has one, and a longer one several.
    Line {
        /// The number of its line in the file, from 1. Each row of a line has it.
        line: usize,
        /// What stands before it, in the margin.
        margin: Margin,
        /// What is drawn, from the left edge on. A row that goes on with a line of code begins with a run of blanks,
        /// its hang, which is no part of the text.
        runs: Vec<Run>,
        /// The columns that are selected, counted as the row is drawn. A selected line end is one
        /// column past the last character: the whole of a line of 17 characters is `0..18`. Only the last row of a
        /// line has a line end.
        selected: Vec<Range<usize>>,
        /// The columns of each match of what is looked for, the one with the cursor too. A match that goes over the
        /// end of a row has a part on both.
        found: Vec<Range<usize>>,
        /// Those of the match that the head of the first selection is in.
        found_here: Option<Range<usize>>,
    },
    /// The one row below the text of `block` that says what its agent does now: `reading src/clock.rs`. It is cut at the
    /// last column of the window. No cursor goes there.
    Doing { block: u64, text: String },
}

/// What the header says of an agent at work on its block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtWork {
    /// How long it works by now, to stand behind the text of the header. It begins with the blanks that are between, so that
    /// it ends at the last column of the window: `      0:04`. `None` while nobody has told the time.
    pub clock: Option<String>,
}

/// What the window shows: the rows of the document that fit it, the cursor, and the status row's
/// text.
///
/// With version A of `fixed_clock.rs` shown in a window of 20 rows, the frame holds the header and
/// lines 1 to 19, and its status reads `main  1 block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub rows: Vec<Row>,
    /// How many rows the window was scrolled in all since it opened, down less up: 10 after `ctrl-d` in a window of
    /// 20 rows, and 0 again after `ctrl-u`. Only what a person does to move through the text counts. Where the window
    /// moves because the text or its room changed, it stays as it was: 3 lines that an agent puts in above, a list
    /// that opens. So the window can slide the text by the difference between two frames.
    pub scrolled: i64,
    /// Where the cursor is drawn; `None` when it is off the rows shown, or there is no text.
    pub cursor: Option<Cursor>,
    pub status: String,
    /// The byte of `status` where the star of the tasks at work stands. `None` while there are none.
    pub status_star: Option<usize>,
    /// Whether a star stands left of the status row, in the margin, where it moves no text: an answer of the core takes
    /// long. It stands there beside an open prompt too.
    pub star_in_the_margin: bool,
    /// How every star of the frame is drawn now.
    pub stars_are: Star,
    /// The whole list of keys while it is open, or the menu, for the window to show as much of as it has room
    /// for, which is `key_rows`. `None` while there are `choices`,
    /// which stand in the same place.
    pub keys: Option<Vec<KeyHint>>,
    /// How many rows `rows` leaves free for `keys`: 17 of 20 for a list of 50 keys that was opened by hand, 4
    /// for a menu of 4, and none while `keys` is `None`.
    pub key_rows: usize,
    /// The line typed so far while the prompt is open, without the `prompt_mark` before it, or the label of
    /// `choices`.
    pub prompt: Option<String>,
    /// What the window shows before `prompt`: `:` for an action, `/` for a text to look for, and nothing with
    /// `choices`, which have a label. Empty while no prompt is open.
    pub prompt_mark: &'static str,
    /// The list to add from or that of the document's lines, while one is open. The prompt's line narrows it, and
    /// `rows` leaves its rows free.
    pub choices: Option<Choices>,
    /// The composition that is open, to draw at the cursor, or in the prompt's line while that is open. It
    /// is no part of the rows: copying text never takes it.
    pub composition: Option<Composition>,
    /// What a begun sequence of keys has typed, to draw where a composition would be: `j` with `j k` bound
    /// where a person types. The next key says whether it goes into the text. The system's input method
    /// knows nothing of it, so it is no composition, and with one open this is `None`.
    pub typed_so_far: Option<String>,
    /// The panel that is open over the document. There are no `rows` and no `cursor` then: it has the whole window,
    /// but for the list of keys and the status row.
    pub panel: Option<Panel>,
    /// The tree of the files, while it is open beside the document. The `rows` are as ever then, broken for the columns that
    /// it leaves, and there is no `cursor`: the keys are for the tree.
    pub side: Option<Side>,
    /// The page that an empty document shows. There are no `rows` and no `cursor` then. It is `None` behind a panel.
    pub start_page: Option<StartPage>,
    /// Whether what is typed goes here. It is `false` for one of two panes, and then no cursor is drawn, in an open prompt
    /// neither.
    pub has_the_keys: bool,
    /// Whether the status row counts how long an agent works, so that it has another text with the next second. It does not
    /// while a prompt is there in its place.
    pub is_at_work: bool,
}

impl Frame {
    /// Whether a star is among what is shown, so that the window has something to move. That in the margin does not count, as
    /// only the window knows whether there is room for it.
    pub fn has_a_star_in_sight(&self) -> bool {
        let in_a_header = |row: &Row| matches!(row, Row::Header { star: Some(_), .. });
        let in_the_panel = self.panel.as_ref().is_some_and(|panel| {
            panel.title_star.is_some() || panel.rows.iter().any(|row| row.star.is_some())
        });
        let in_a_list = self.choices.as_ref().is_some_and(|choices| {
            let mut rows = choices.rows.iter();
            rows.any(|row| row.star.is_some())
        });
        let is_the_status_seen = self.prompt.is_none();
        self.rows.iter().any(in_a_header)
            || in_the_panel
            || in_a_list
            || (is_the_status_seen && self.status_star.is_some())
            || self.start_page.as_ref().is_some_and(StartPage::has_stars)
    }

    /// The same in a pane that does not have the keys: no cursor is in it, and no header is marked as the one with it. No
    /// panel is open there.
    pub(crate) fn without_the_keys(mut self) -> Frame {
        for row in &mut self.rows {
            if let Row::Header { has_the_cursor, .. } = row {
                *has_the_cursor = false;
            }
        }
        Frame {
            cursor: None,
            has_the_keys: false,
            start_page: self.start_page.map(StartPage::without_the_keys),
            ..self
        }
    }
}

/// The panel over the document: a list to read row by row, such as what agents changed.
///
/// `title` stands above `rows`, of which there are as many as the window has room for: 19 in one of 20 rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    /// `to review: 5 changes by 2 agents`, and what a person is to know of the whole list.
    pub title: String,
    /// The byte of `title` where a star stands, while the core is slow to say what the rows are.
    pub title_star: Option<usize>,
    pub rows: Vec<PanelRow>,
    /// The row that a key acts on, counted from 0. `None` where there is none.
    pub cursor: Option<usize>,
}

/// One row of a panel, as it is drawn, its indentation too: `    ▸ fn now  fixed_clock.rs  35-38  +2 -1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelRow {
    pub text: String,
    pub is: PanelRowIs,
    /// The byte of `text` where a star stands: in the header of a task whose agent is at work, or where lines are awaited.
    pub star: Option<usize>,
}

/// What a row of a panel is, for the window to color it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRowIs {
    /// It names who made the changes below it.
    Header,
    Change,
    /// A change that is not in the core any more as it stands here.
    ChangedSince,
    /// A line that the change took out.
    OldLine,
    /// A line that it put in.
    NewLine,
    /// A line of a version of a definition that the version before has too.
    SameLine,
    /// A line of what a task was given for, or of what its agent said.
    OfATask,
}

/// The panel beside the document. Its rows stand at the left of the text's rows, each as far down as its own place in
/// `rows` says, and the text's rows are `columns` narrower for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// 32, or a third of a window with fewer than 96.
    pub columns: usize,
    /// As many as the window has room for above an open list of keys, or fewer.
    pub rows: Vec<SideRow>,
    /// The row that a key acts on, counted from 0. `None` where there is none.
    pub cursor: Option<usize>,
}

/// One row beside the document: its text, which is its indentation, `▸` or `▾` where it is closed or open, and its name,
/// and its mark apart from that. The text takes `columns` less 3 at most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideRow {
    pub text: String,
    pub is: SideRowIs,
    /// `●` where all of it is in the document, and `◦` where a part is. It stands in the column before the last, however
    /// wide the letters of the text turn out to be.
    pub mark: Option<char>,
}

/// What a row beside the document is, for the window to color it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideRowIs {
    Plain,
    /// It is drawn fainter than the others: a file that Git ignores, a link, or a row that says something.
    StandsBack,
}

/// A list that the prompt's line narrows, as the window shows it: the files to add from, the nodes of one of them,
/// the lines of the document, or the definitions or files of the repository. The prompt of a task is one too, with what
/// the task is about for its label, and so is that of a new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    /// What the prompt's line is shown after: `add: `, `add: fixed_clock.rs > ` for the nodes of a file, or
    /// `lines: `, `definitions: `, `files: `, `new file: `, or `task for fn now: ` for an instruction to an agent.
    pub label: String,
    /// At most `CHOICE_ROWS`, those around the chosen one, top first. There is none where the line leaves
    /// none, or the core has not given them yet. Below them is one more while there is something to say of the list, such as
    /// that the repository is still read. For a task and a new file that is the only one.
    pub rows: Vec<Choice>,
}

/// One row of such a list: a path, `function_item  fn now(&self) -> SystemTime {`, or
/// `fixed_clock.rs  36    self.time`, or `FixedClock::now  fn  src/platform/adapters/fixed_clock.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub text: String,
    pub is: ChoiceIs,
    /// The bytes of `text` that are what was typed, for the window to mark. Only the lists of the repository's definitions
    /// and files have any.
    pub marks: Vec<Range<usize>>,
    /// Whether it is drawn fainter than the others, as a file that Git ignores is. The chosen one is drawn as chosen.
    pub stands_back: bool,
    /// The byte of `text` where a star stands, as before `reading the repository`.
    pub star: Option<usize>,
}

impl Choice {
    /// A row that says `text`, and is none to choose.
    pub(crate) fn that_says(text: String) -> Choice {
        Choice {
            text,
            is: ChoiceIs::NotToBeChosen,
            marks: Vec::new(),
            stands_back: false,
            star: None,
        }
    }
}

/// Whether a row of the list is the one that would be accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceIs {
    Chosen,
    ToChoose,
    /// It is below the others and says something of them all: why no agent was started, why a block was not added,
    /// or that the repository is still read.
    NotToBeChosen,
}

impl ChoiceIs {
    /// What the row at `place` is, with the row at `chosen` the one that is chosen. With `None` no row is.
    pub(crate) fn for_a_row(place: usize, chosen: Option<usize>) -> ChoiceIs {
        if chosen == Some(place) {
            ChoiceIs::Chosen
        } else {
            ChoiceIs::ToChoose
        }
    }
}

/// One line of the list of keys: `w`, `move next_word_start` and `Moves each cursor to the target.`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHint {
    /// The keys as a mapping spells them, or `click`, `drag` or `wheel`.
    pub keys: String,
    /// The name the mapping gives the binding, if it does: `find a definition` for `space a`.
    pub name: Option<String>,
    /// The text of the action, or of each with `, ` between two.
    pub actions: String,
    /// What the registry says of the action, or of each in turn.
    pub sentence: String,
}

impl KeyHint {
    /// What the keys do, in the fewest words there are: the name, or the text of the actions where there is
    /// none. `space a` has `find a definition`, and `g g` has `move first_line`.
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.actions)
    }
}

/// The cursor in a frame: its row, counted from 0 at the top of the frame, its column as the row is
/// drawn (a tab runs to the next stop of 4), and its shape.
///
/// On the first line of version A of `fixed_clock.rs`, below the header, it is at row 1, column 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub column: usize,
    pub shape: CursorShape,
}

/// How the cursor is drawn: a bar before a character, or a block over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Bar,
    Block,
    /// A block with nothing in it, over a text that nobody types in. No mapping asks for it.
    Hollow,
}
