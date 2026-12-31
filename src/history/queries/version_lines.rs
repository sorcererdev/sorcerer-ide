//! The `version_lines` query of the history feature: the lines of one version, with what it changed.

use crate::history::internals::domain::history_refusal::HistoryRefusal;
use crate::history::internals::domain::kept_version::{KeptVersion, TextOfAVersion, VersionId};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::main::History;
use crate::history::queries::that_may_be_shown::that_may_be_shown;
use crate::kernel::compared_lines::{ComparedLine, LineIs, compared_lines};

/// How many lines are given at most. A person who opens a version of a whole file is told how many more there are.
pub const MOST_LINES: usize = 2_000;

/// How many characters of a line are given at most. No window is as wide.
pub const LONGEST_LINE: usize = 1_000;

/// The longest text, in lines, that is compared with the one before. One that is longer is given with no line marked.
const LONGEST_COMPARED: usize = 10_000;

/// One line of a version, or of the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionLine {
    pub is: LineIs,
    pub text: String,
}

/// What a person sees of a version that they open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionLines {
    pub lines: Vec<VersionLine>,
    /// How many lines are left out behind them.
    pub more: usize,
}

/// The `version_lines` query: the whole text of the version, each line with whether it was there in the version before, and
/// the lines of that one which are gone.
///
/// Where nobody saw the version come, as with one that was there when the history first heard of the file, and where the one
/// before it is of a file that Git ignores now, no line is marked as new. The end of a definition
/// has the lines that went. A version of a file that Git ignores now is refused as
/// `NoSuchVersion`.
///
/// A query changes nothing and never calls a command, so it can run while a command is running and while a change is
/// written.
pub fn version_lines(history: &History, id: VersionId) -> Result<VersionLines, HistoryRefusal> {
    let version = version_shown(history, id)?;
    let text = match text_of(history, version.id)? {
        TextOfAVersion::Text(text) => text,
        TextOfAVersion::Gone => String::new(),
        TextOfAVersion::NotThere => return Err(HistoryRefusal::TextNotThere),
    };
    let before = text_before(history, &version)?;
    let lines = match &before {
        Some(before) if can_be_compared(before, &text) => compared_lines(before, &text),
        _ => with_none_marked(&text),
    };
    Ok(cut(&lines))
}

/// `None` where nobody can say what was there before.
fn text_before(history: &History, version: &KeptVersion) -> Result<Option<String>, HistoryRefusal> {
    if version.has_nothing_to_compare_with() {
        return Ok(None);
    }
    let Some(from) = version.goes_on_from() else {
        return Ok(Some(String::new()));
    };
    Ok(match text_of(history, from.id)? {
        TextOfAVersion::Text(text) => Some(text),
        TextOfAVersion::Gone => Some(String::new()),
        TextOfAVersion::NotThere => None,
    })
}

pub(in crate::history) fn text_of(
    history: &History,
    id: VersionId,
) -> Result<TextOfAVersion, HistoryRefusal> {
    history.kept.text_of(id).map_err(cannot_be_read)
}

fn cannot_be_read(not_read: NotKept) -> HistoryRefusal {
    HistoryRefusal::CannotBeRead {
        why: not_read.why(),
    }
}

/// The version `id`, if it may be shown: one of a file that Git ignores now is refused like one that is not there.
pub(in crate::history) fn version_shown(
    history: &History,
    id: VersionId,
) -> Result<KeptVersion, HistoryRefusal> {
    let kept = history.kept.version(id).map_err(cannot_be_read)?;
    let shown = that_may_be_shown(history, kept.into_iter().collect());
    let version = shown.into_iter().next();
    version.ok_or(HistoryRefusal::NoSuchVersion { version: id })
}

fn can_be_compared(before: &str, text: &str) -> bool {
    let is_short = |text: &str| text.lines().count() <= LONGEST_COMPARED;
    is_short(before) && is_short(text)
}

fn with_none_marked(text: &str) -> Vec<ComparedLine<'_>> {
    let is = LineIs::InBoth;
    text.lines().map(|text| ComparedLine { is, text }).collect()
}

fn cut(lines: &[ComparedLine]) -> VersionLines {
    let given = lines.iter().take(MOST_LINES).map(|line| VersionLine {
        is: line.is,
        text: line.text.chars().take(LONGEST_LINE).collect(),
    });
    VersionLines {
        lines: given.collect(),
        more: lines.len().saturating_sub(MOST_LINES),
    }
}
