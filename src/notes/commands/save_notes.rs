//! The `save_notes` command of the notes feature: what a person wrote in the notes goes to the disk, and no code does.

use crate::documents::commands::save_document::{SavedFile, save_those_files};
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::workspace::{Author, FilePath};

/// The `save_notes` command: saves each file of the notes that has unsaved edits, and says what became of each, as
/// `save_document` does. A source file whose code is shown among the notes stays as it is: a person who leaves the notes has
/// not said that the code is done.
///
/// With `1.md` and `src/clock.rs` unsaved, it saves `1.md` and names nothing else.
pub fn save_notes(notes: &Notes) -> Result<Vec<SavedFile>, NotesRefusal> {
    let document = notes_document()?;
    let is_a_note = FilePath::is_the_editors_own;
    Ok(save_those_files(
        &notes.documents,
        &document,
        Author::Person,
        is_a_note,
    )?)
}
