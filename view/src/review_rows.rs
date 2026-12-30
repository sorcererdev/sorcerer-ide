//! What the panel says of a change and of the agents that made it, as text.

use std::collections::BTreeSet;

use sorcerer_ide::protocol::messages::{WireAgent, WireReviewRow, WireRowIs};

use crate::choosing::last_part;
use crate::local_time::LocalTime;
use crate::question::cut_in_the_middle;

/// The most characters of the name of a change and of its file. A window of the size it opens with has about 120
/// columns, and the lines and the counts stand behind the two.
const MOST_OF_A_NAME: usize = 32;
const MOST_OF_A_FILE: usize = 36;
const MOST_OF_A_CLIENT: usize = 40;

/// Said of a row that is not in the core any more as the person has read it, in the place of its lines and counts.
const CHANGED: &str = "changed: g reads it again";

/// What the row of a change says, by its columns: `fn now`, `fixed_clock.rs`, `35-38` and `+2 -1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Columns {
    name: String,
    file: String,
    lines: String,
    counts: String,
}

/// How wide the first three columns are: each as its widest text in the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Widths {
    name: usize,
    file: usize,
    lines: usize,
}

/// The names that more than one file of the list has, such as `mod.rs`. Their rows have the whole path.
pub(crate) struct NamesOfSeveral<'a>(BTreeSet<&'a str>);

impl<'a> NamesOfSeveral<'a> {
    pub(crate) fn among(rows: impl Iterator<Item = &'a WireReviewRow>) -> NamesOfSeveral<'a> {
        let files: BTreeSet<&str> = rows.map(|row| row.file.as_str()).collect();
        let mut names = BTreeSet::new();
        let seen_before = files.into_iter().map(last_part);
        NamesOfSeveral(seen_before.filter(|name| !names.insert(*name)).collect())
    }
}

impl Columns {
    pub(crate) fn of(row: &WireReviewRow, names_of_several: &NamesOfSeveral) -> Columns {
        Columns {
            name: cut_in_the_middle(&name_text(row), MOST_OF_A_NAME),
            file: cut_in_the_middle(file_text(row, names_of_several), MOST_OF_A_FILE),
            lines: lines_text(row),
            counts: counts_text(row),
        }
    }

    /// Says the lines of `row` once more, which has moved in its file.
    pub(crate) fn take_the_lines_of(&mut self, row: &WireReviewRow) {
        self.lines = lines_text(row);
    }

    /// The columns side by side, each as wide as `widths` says.
    pub(crate) fn text(&self, widths: Widths) -> String {
        let Widths { name, file, lines } = widths;
        let text = format!(
            "{:name$}  {:file$}  {:lines$}  {}",
            self.name, self.file, self.lines, self.counts
        );
        text.trim_end().to_string()
    }

    /// The same for a row that has changed since it was read.
    pub(crate) fn text_once_changed(&self, widths: Widths) -> String {
        let Widths { name, file, .. } = widths;
        format!("{:name$}  {:file$}  {CHANGED}", self.name, self.file)
    }
}

impl Widths {
    /// These, or as much wider as `columns` needs.
    pub(crate) fn with(self, columns: &Columns) -> Widths {
        let wider = |width: usize, text: &str| width.max(text.chars().count());
        Widths {
            name: wider(self.name, &columns.name),
            file: wider(self.file, &columns.file),
            lines: wider(self.lines, &columns.lines),
        }
    }
}

fn name_text(row: &WireReviewRow) -> String {
    match &row.what {
        WireRowIs::Definition { word, name } => format!("{word} {name}"),
        WireRowIs::RestOfFile => "the rest of the file".to_string(),
        WireRowIs::NewFile => "new file".to_string(),
        WireRowIs::DeletedFile => "deleted file".to_string(),
        WireRowIs::Renamed { from } => format!("renamed from {from}"),
    }
}

/// The name of the file, or its path where that is news or another file has the same name.
fn file_text<'a>(row: &'a WireReviewRow, names_of_several: &NamesOfSeveral) -> &'a str {
    let name = last_part(&row.file);
    let is_in_a_file = matches!(
        row.what,
        WireRowIs::Definition { .. } | WireRowIs::RestOfFile
    );
    if is_in_a_file && !names_of_several.0.contains(name) {
        name
    } else {
        &row.file
    }
}

/// `35-38`, or `12` for one line. The row of a whole file has none.
fn lines_text(row: &WireReviewRow) -> String {
    let (first, last) = row.lines;
    match row.what {
        WireRowIs::NewFile | WireRowIs::DeletedFile | WireRowIs::Renamed { .. } => String::new(),
        _ if first == last => first.to_string(),
        _ => format!("{first}-{last}"),
    }
}

/// How many lines came and went: `+2 -1`, or `+40` where none went.
fn counts_text(row: &WireReviewRow) -> String {
    let came: usize = row.hunks.iter().map(|hunk| hunk.new.len()).sum();
    let went: usize = row.hunks.iter().map(|hunk| hunk.old.len()).sum();
    let counts = [('+', came), ('-', went)].into_iter();
    let counts = counts.filter(|(_, count)| *count > 0);
    let texts: Vec<String> = counts
        .map(|(sign, count)| format!("{sign}{count}"))
        .collect();
    texts.join(" ")
}

/// Who made the changes of a group: `session 2`, `sessions 1 and 2`, or `session 1 of 12-29 14:05` for an agent of an
/// earlier run of the core, whose number another agent has now.
pub(crate) fn agents_text(by: &[WireAgent], time: LocalTime) -> String {
    let numbers = |agent: &WireAgent| agent.session.to_string();
    if by.len() > 1 && by.iter().all(|agent| agent.of_this_run) {
        return format!("sessions {}", joined_text(by.iter().map(numbers).collect()));
    }
    let agents = by.iter().map(|agent| agent_text(agent, time));
    joined_text(agents.collect())
}

fn agent_text(agent: &WireAgent, time: LocalTime) -> String {
    let session = agent.session;
    if agent.of_this_run {
        format!("session {session}")
    } else {
        let day = time.day_and_time(agent.first_change);
        format!("session {session} of {day}")
    }
}

/// What stands behind the name of a single agent: its program, and when it began, as in `  claude-code  14:05`. The
/// time of an agent of an earlier run is in its name.
pub(crate) fn about_the_agent_text(by: &[WireAgent], time: LocalTime) -> String {
    let [agent] = by else {
        return String::new();
    };
    let client = agent.client.as_deref().and_then(client_text);
    let client = client.map(|client| cut_in_the_middle(client, MOST_OF_A_CLIENT));
    let began = agent
        .of_this_run
        .then(|| time.hour_and_minute(agent.first_change));
    client
        .into_iter()
        .chain(began)
        .map(|word| format!("  {word}"))
        .collect()
}

/// The name of a program without its version, which is of no help here. The agent of a task that the core does not keep
/// any more has the whole of its own: `task 2  make now monotonic`.
fn client_text(client: &str) -> Option<&str> {
    let name = client.split_whitespace().next();
    if name == Some("task") {
        Some(client)
    } else {
        name
    }
}

/// `a`, `a and b`, or `a, b and c`.
pub(crate) fn joined_text(mut words: Vec<String>) -> String {
    let last = words.pop().unwrap_or_default();
    if words.is_empty() {
        last
    } else {
        format!("{} and {last}", words.join(", "))
    }
}

/// `1 change` or `3 changes`.
pub(crate) fn count_text(count: usize, word: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {word}{ending}")
}
