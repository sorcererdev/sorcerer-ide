//! What the panel says of a task: its header, which goes with what the core tells, and below that all that was asked and
//! all that the agent said.

use sorcerer_ide::protocol::messages::WireTask;

use crate::columns::{cut_at_the_end, cut_in_the_middle};
use crate::local_time::LocalTime;
use crate::question::lines_text;
use crate::selections::row_starts::Room;
use crate::star::STAR;
use crate::tasks::given_for;

/// The most columns of the title and of the words in a header. A window of the size it opens with has about 120
/// columns.
const MOST_OF_A_TITLE: usize = 40;
const MOST_OF_THE_WORDS: usize = 50;

/// The most columns of a line below the header, and of the path in the first of them. Longer lines go on in the next.
const MOST_OF_A_LINE: usize = 100;
const MOST_OF_A_PATH: usize = 50;

/// How many columns a tab takes, as in the lines of the code.
const TAB: &str = "    ";

/// Said of a task that the core does not have any more: a person had it forget the task, 20 others came after it, or the
/// core has ended.
const FORGOTTEN: &str = "forgotten";

/// Stands behind what only `stop_task` ends.
const S_STOPS_IT: &str = "    s stops it";

/// A task as the panel shows it. The header is one row, such as
/// `task 2  make now monotonic  working since 14:05: replace_node    s stops it`.
pub(crate) struct TaskHeader {
    pub(crate) number: u64,
    /// Its time and its instruction. With the number they tell it from the tasks of another run of the core.
    given: (u64, String),
    pub(crate) state: State,
    title: String,
    /// What stands behind the title: `done: I added one.`
    says: String,
    /// The lines that `open_row` shows.
    below: Vec<String>,
}

/// What a key can do with a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// `starting` or `working`: it can be stopped.
    AtWork,
    Stopping,
    /// It is done, was stopped or has failed, and can be forgotten.
    Over,
    /// The core does not have it.
    Forgotten,
}

impl TaskHeader {
    pub(crate) fn of(task: &WireTask, time: LocalTime) -> TaskHeader {
        let state = match task.state.as_str() {
            "starting" | "working" => State::AtWork,
            "stopping" => State::Stopping,
            _ => State::Over,
        };
        TaskHeader {
            number: task.number,
            given: (task.given_at, task.instruction.clone()),
            state,
            title: cut_in_the_middle(&on_one_line(&task.title), MOST_OF_A_TITLE),
            says: says_text(task, time),
            below: lines_below(task, time),
        }
    }

    /// The same once the core has it no more. All that was said can still be read.
    pub(crate) fn forget(&mut self) {
        self.state = State::Forgotten;
        self.says = FORGOTTEN.to_string();
    }

    pub(crate) fn is_of_the_same(&self, other: &TaskHeader) -> bool {
        (self.number, &self.given) == (other.number, &other.given)
    }

    /// `task 2`.
    pub(crate) fn name(&self) -> String {
        format!("task {}", self.number)
    }

    /// It begins with the star while an agent is at work on the task, also once it is to stop.
    pub(crate) fn text(&self) -> String {
        let star = if self.is_at_work() {
            format!("{STAR} ")
        } else {
            String::new()
        };
        let stops = match self.state {
            State::AtWork => S_STOPS_IT,
            State::Stopping | State::Over | State::Forgotten => "",
        };
        format!(
            "{star}{}  {}  {}{stops}",
            self.name(),
            self.title,
            self.says
        )
    }

    /// Whether its program has not ended.
    pub(crate) fn is_at_work(&self) -> bool {
        matches!(self.state, State::AtWork | State::Stopping)
    }

    pub(crate) fn below(&self) -> &[String] {
        &self.below
    }
}

fn says_text(task: &WireTask, time: LocalTime) -> String {
    let with = |state: &str, what: Option<&str>| match what {
        Some(what) => format!("{state}: {what}"),
        None => state.to_string(),
    };
    match task.state.as_str() {
        "working" => {
            let since = format!("working since {}", time.hour_and_minute(task.given_at));
            with(&since, task.tool.as_deref())
        }
        "failed" => with("failed", task.why.as_deref()),
        state => with(state, first_words(&task.words).as_deref()),
    }
}

/// The first line that says something.
fn first_words(words: &str) -> Option<String> {
    let line = words.lines().find(|line| !line.trim().is_empty())?;
    Some(cut_at_the_end(on_one_line(line).trim(), MOST_OF_THE_WORDS).text)
}

/// Where and when the task was given, the whole instruction, and all the words, each line as wide as a window can show.
fn lines_below(task: &WireTask, time: LocalTime) -> Vec<String> {
    let given = time.hour_and_minute(task.given_at);
    let place = given_for(task).map_or_else(String::new, |(file, lines)| {
        let file = cut_in_the_middle(file, MOST_OF_A_PATH);
        format!(" for {} of {file}", lines_text(lines))
    });
    let mut below = vec![format!("given at {given}{place}:")];
    below.extend(wrapped(&task.instruction));
    if !task.words.trim().is_empty() {
        below.push("it said:".to_string());
        below.extend(wrapped(&task.words));
    }
    below
}

/// The lines of `text`, those that are too long on several. They break at a blank where there is one.
fn wrapped(text: &str) -> Vec<String> {
    let lines = text.trim_end().lines().map(on_one_line);
    lines.flat_map(|line| rows_of(&line)).collect()
}

/// The rows of one line, those that go on with it at its indentation.
fn rows_of(line: &str) -> Vec<String> {
    let room = Room::for_prose(MOST_OF_A_LINE);
    let hang = " ".repeat(room.hang_of(line));
    let rows = room.rows_of(line).enumerate();
    rows.map(|(index, row)| {
        let before = if index == 0 { "" } else { &hang };
        format!("{before}{}", &line[row]).trim_end().to_string()
    })
    .collect()
}

/// `line` with its tabs as blanks, and without the characters that no window can show.
fn on_one_line(line: &str) -> String {
    let line = line.replace('\t', TAB);
    line.chars().filter(|it| !it.is_control()).collect()
}
