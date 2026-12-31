//! The versions of a definition, as the text that the command line prints.

use crate::protocol::messages::{
    WireHistory, WireLineIs, WireTextNow, WireVersion, WireVersionLine,
};

/// The definition, then a line for each version, the newest first:
///
/// ```text
/// function impl Clock for FixedClock.now of src/fixed_clock.rs
///   not saved yet  +2 -1
///   3 minutes ago  claude-code  by an agent  +2 -1
///   2 days ago  Ann  saved  +10 -0  was now of src/clock.rs
/// there are older ones
/// ```
///
/// The core says when it was asked, so the times need no clock here.
pub fn history_text(history: &WireHistory) -> String {
    let title = std::iter::once(title_text(history));
    let why = history.why.iter().map(|why| format!("  {why}"));
    let now = history.now.iter().map(now_text);
    let versions = history
        .versions
        .iter()
        .map(|version| version_text(version, history));
    let more = history.more.then(|| "there are older ones".to_string());
    let lines: Vec<String> = title
        .chain(why)
        .chain(now)
        .chain(versions)
        .chain(more)
        .collect();
    lines.join("\n")
}

/// The lines of a version, `+` before each that is new and `-` before each that is gone.
pub fn version_lines_text(lines: &[WireVersionLine], more: usize) -> String {
    let shown = lines.iter().map(|line| {
        let sign = match line.is {
            WireLineIs::Same => ' ',
            WireLineIs::New => '+',
            WireLineIs::Gone => '-',
        };
        format!("{sign} {}", line.text).trim_end().to_string()
    });
    let left_out = (more > 0).then(|| format!("and {more} more lines"));
    shown.chain(left_out).collect::<Vec<_>>().join("\n")
}

fn title_text(history: &WireHistory) -> String {
    let WireHistory {
        file, name, kind, ..
    } = history;
    match (name.as_str(), kind.as_str()) {
        ("", _) => file.clone(),
        (name, "") => format!("{name} of {file}"),
        (name, kind) => format!("{kind} {name} of {file}"),
    }
}

fn now_text(now: &WireTextNow) -> String {
    let is = if now.unsaved {
        "not saved yet"
    } else {
        "not in the history yet"
    };
    format!("  {is}{}", changed_text(now.changed))
}

fn version_text(version: &WireVersion, history: &WireHistory) -> String {
    let ago = ago_text(history.asked_at.saturating_sub(version.at));
    let by = version.by.as_ref().map(|by| format!("  {by}"));
    let was = version.was.as_ref().map(|was| match was.name.as_str() {
        "" => format!("  was {}", was.file),
        name => format!("  was {name} of {}", was.file),
    });
    format!(
        "  {ago}{}  {}{}{}{}{}",
        by.unwrap_or_default(),
        version.how,
        if version.gone { "  deleted" } else { "" },
        changed_text(version.changed),
        was.unwrap_or_default(),
        if version.guess { "  a guess" } else { "" },
    )
}

/// `  +2 -1`, and nothing where that was not counted.
fn changed_text(changed: Option<(usize, usize)>) -> String {
    changed.map_or(String::new(), |(new, gone)| format!("  +{new} -{gone}"))
}

/// `3 minutes ago`, in whole minutes, hours or days.
fn ago_text(seconds: u64) -> String {
    let (many, what) = match seconds {
        0..60 => return "just now".to_string(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let s = if many == 1 { "" } else { "s" };
    format!("{many} {what}{s} ago")
}
