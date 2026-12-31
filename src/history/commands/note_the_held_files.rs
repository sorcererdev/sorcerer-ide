//! The `note_the_held_files` command of the history feature: puts in line what every held file is when the core starts.

use std::collections::BTreeSet;

use crate::history::main::History;
use crate::kernel::text::Text;
use crate::workspace::queries::held_files::held_files;
use crate::workspace::queries::unsaved_files::unsaved_files;
use crate::workspace::{FilePath, Refusal};

/// The `note_the_held_files` command: puts one change by nobody in line, of every file that is held with nothing unsaved.
/// What was there before is not known.
///
/// It is for the start of the core. A file that is as the store has it adds nothing there. One that was saved just before
/// the core crashed, or changed while no core ran, is found by this.
///
/// It is called once, by the thread that records. Files are read for it, so the draft's lock is taken only after that.
pub fn note_the_held_files(history: &History) {
    let Ok(held) = held_with_nothing_unsaved(history) else {
        return;
    };
    let mut draft = history.draft();
    let changes = draft.held_at_the_start(held, history.clock.now());
    history.line.put(changes);
}

/// The unsaved files are asked for last: a file that is typed in meanwhile is then among them.
fn held_with_nothing_unsaved(history: &History) -> Result<Vec<(FilePath, Text)>, Refusal> {
    let held = held_files(&history.workspace)?;
    let unsaved = unsaved_files(&history.workspace)?;
    let unsaved: BTreeSet<FilePath> = unsaved.into_iter().map(|one| one.file).collect();
    Ok(held
        .into_iter()
        .filter(|(file, _)| !unsaved.contains(file))
        .collect())
}
