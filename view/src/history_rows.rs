//! What the panel of the versions of a definition says, as text: its title, a row for each version, and the lines of one.

use sorcerer_ide::protocol::messages::{
    WireHistory, WireLineIs, WireTextNow, WireVersion, WireVersionLine, WireWas,
};
use unicode_width::UnicodeWidthStr;

use crate::choosing::last_part;
use crate::frame::{PanelRow, PanelRowIs};
use crate::local_time::LocalTime;
use crate::review_rows::count_text;
use crate::star::STAR;

/// How many columns a tab of the code takes in a row. A row has no stops for one to go to.
const TAB: &str = "    ";

/// One version as the panel shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VersionRow {
    /// By which its lines are asked for.
    pub(crate) id: String,
    /// `today 14:05  claude-code  by an agent  +2 -1`, without the arrow before it.
    pub(crate) text: String,
}

/// `history of impl Clock for FixedClock.now in fixed_clock.rs: 4 versions`. With no version it says why, and with some it
/// says behind them why the newest changes may be missing.
pub(crate) fn title_text(history: &WireHistory) -> String {
    let file = last_part(&history.file);
    let of = match history.name.as_str() {
        "" => file.to_string(),
        name => format!("{name} in {file}"),
    };
    let count = count_text(history.versions.len(), "version");
    let count = match (history.versions.len(), history.more) {
        (0, _) => None,
        (_, true) => Some(format!("the newest {count}")),
        (_, false) => Some(count),
    };
    let said: Vec<String> = count.into_iter().chain(history.why.clone()).collect();
    if said.is_empty() {
        format!("history of {of}: no version")
    } else {
        format!("history of {of}: {}", said.join(". "))
    }
}

/// `now  not saved yet  +1 -1`: the text in the buffer, which is in no version.
pub(crate) fn now_text(now: &WireTextNow) -> String {
    let is = if now.unsaved {
        "not saved yet"
    } else {
        "not in the history yet"
    };
    joined(&["now", is, &changed_text(now.changed)])
}

/// A row for each version, with the times and the names below each other. The times are those of the person's clock, and
/// `today` is the day on which the list was read.
pub(crate) fn rows_of(history: &WireHistory, local_time: LocalTime) -> Vec<VersionRow> {
    let whens = history.versions.iter();
    let whens = whens.map(|version| local_time.told_on(history.asked_at, version.at));
    let whens: Vec<String> = whens.collect();
    let bys = history.versions.iter();
    let bys: Vec<&str> = bys
        .map(|version| version.by.as_deref().unwrap_or_default())
        .collect();
    let widest_when = whens.iter().map(|when| when.width()).max().unwrap_or(0);
    let widest_by = bys.iter().map(|by| by.width()).max().unwrap_or(0);
    let versions = history.versions.iter().zip(whens.iter().zip(bys));
    versions
        .map(|(version, (when, by))| VersionRow {
            id: version.id.clone(),
            text: joined(&[
                &padded(when, widest_when),
                &padded(by, widest_by),
                &what_text(version, &history.file),
            ]),
        })
        .collect()
}

/// `by an agent  +2 -1  was sum in b.rs  a guess`.
fn what_text(version: &WireVersion, file: &str) -> String {
    let was = version.was.as_ref().map(|was| was_text(was, file));
    joined(&[
        &version.how,
        if version.gone { "deleted" } else { "" },
        &changed_text(version.changed),
        &was.unwrap_or_default(),
        if version.guess { "a guess" } else { "" },
    ])
}

/// `was sum` in the same `file`, else `was sum in b.rs`, and `was b.rs` for a file as a whole.
fn was_text(was: &WireWas, file: &str) -> String {
    let before = last_part(&was.file);
    match was.name.as_str() {
        "" => format!("was {before}"),
        name if was.file == file => format!("was {name}"),
        name => format!("was {name} in {before}"),
    }
}

/// `+2 -1`, and nothing where that was not counted.
fn changed_text(changed: Option<(usize, usize)>) -> String {
    changed.map_or(String::new(), |(new, gone)| format!("+{new} -{gone}"))
}

/// The parts that say something, two blanks apart.
fn joined(parts: &[&str]) -> String {
    let said = parts.iter().filter(|part| !part.is_empty()).copied();
    said.collect::<Vec<_>>().join("  ")
}

fn padded(text: &str, columns: usize) -> String {
    let missing = columns.saturating_sub(text.width());
    format!("{text}{}", " ".repeat(missing))
}

/// The rows below an open version: its whole text, with `+` before what is new in it and `-` before what is gone. Behind
/// them is said how many are left out.
pub(crate) fn rows_of_the_lines(lines: &[WireVersionLine], more: usize) -> Vec<PanelRow> {
    let left_out = (more > 0).then(|| row_that_says(&format!("and {more} more lines")));
    lines.iter().map(row_of_a_line).chain(left_out).collect()
}

fn row_of_a_line(line: &WireVersionLine) -> PanelRow {
    let (sign, is) = match line.is {
        WireLineIs::Same => (' ', PanelRowIs::SameLine),
        WireLineIs::New => ('+', PanelRowIs::NewLine),
        WireLineIs::Gone => ('-', PanelRowIs::OldLine),
    };
    PanelRow {
        text: format!("    {sign} {}", line.text.replace('\t', TAB))
            .trim_end()
            .to_string(),
        is,
        star: None,
    }
}

/// A row below a version that is no line of it, such as why its lines cannot be shown.
pub(crate) fn row_that_says(text: &str) -> PanelRow {
    PanelRow {
        text: format!("      {text}"),
        is: PanelRowIs::SameLine,
        star: None,
    }
}

/// The row below a version whose lines are still to come, once that takes long: a star and nothing else.
pub(crate) fn row_that_waits() -> PanelRow {
    let row = row_that_says(STAR);
    PanelRow {
        star: row.text.find(STAR),
        ..row
    }
}
