//! The `end_the_round` command of the history feature: puts in line what one round of looks at the disk has found.

use crate::history::main::History;

/// The `end_the_round` command: every held file was looked at, and the events of that were followed. What was found is one
/// change by nobody, whatever the number of files: after a switch of branch with 40 files open it is one change of 40
/// files, so that a function that moved between two of them can be followed. Nothing found is no change.
pub fn end_the_round(history: &History) {
    let mut draft = history.draft();
    let found = draft.the_round_has_ended();
    history.line.put(found.into_iter().collect());
}
