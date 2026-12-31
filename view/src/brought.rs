//! Who brought a block and why, in the words that a header and the status row have for it.

use sorcerer_ide::protocol::messages::WireBrought;
use unicode_width::UnicodeWidthStr;

use crate::columns::cut_to_fit;

/// The columns that the name of an agent takes at most, as the person is to read the why behind it.
const COLUMNS_OF_A_NAME: usize = 24;

/// The blanks between the text of a header and who brought its block.
const BLANKS_BETWEEN: usize = 2;

/// What a header with the text `header` says of who brought its block: `task 1: reads the time`. In a window of so many
/// `columns` it is cut with a `…` at the last one, and it is `None` where the text leaves it no room.
pub(crate) fn brought_beside(
    header: &str,
    brought: &WireBrought,
    columns: Option<usize>,
) -> Option<String> {
    let who = who_text(&brought.by, brought.task);
    let said = format!("{who}: {}", brought.why);
    let Some(columns) = columns else {
        return Some(said);
    };
    let room = columns.saturating_sub(header.width() + BLANKS_BETWEEN);
    Some(cut_to_fit(&said, room)).filter(|said| !said.is_empty())
}

/// `task 1` for the agent of a task, and else the beginning of its name, `by`: 24 columns at most. The agent of a task has
/// the task before its title, as in `task 1  show the clock`, and only that is said.
pub(crate) fn who_text(by: &str, task: Option<u64>) -> String {
    let before_the_title = || by.split("  ").next().unwrap_or(by);
    task.map_or_else(
        || cut_to_fit(before_the_title(), COLUMNS_OF_A_NAME),
        |task| format!("task {task}"),
    )
}
