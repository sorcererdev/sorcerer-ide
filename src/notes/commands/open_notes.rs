//! The `open_notes` command of the notes feature: makes the file of the notes where it is missing.

use crate::notes::internals::domain::places::{ignore_file, notes_file};
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::workspace::commands::create_file::{CreateFileRequest, create_file};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::{Author, FilePath, Refusal};

/// The text of the `.gitignore` beside the notes: Git ignores all that is in the folder, this file too.
const ALL_OF_THE_FOLDER: &str = "*\n";

/// The `open_notes` command: the file of the notes, which is there when this returns.
///
/// In a repository that never had notes it makes two files and saves both, as the person: `.sorcerer-ide/.gitignore`,
/// which has Git ignore the folder, and `.sorcerer-ide/notes.md` with nothing in it. No file of the repository's own is
/// changed. A file that is there keeps its text.
///
/// The ignoring file is made first, so that the notes are never on the disk without it.
pub fn open_notes(notes: &Notes) -> Result<FilePath, NotesRefusal> {
    made_where_missing(notes, ignore_file()?, ALL_OF_THE_FOLDER)?;
    let file = notes_file()?;
    made_where_missing(notes, file.clone(), "")?;
    Ok(file)
}

/// Makes `file` with `text` and saves it, unless something is there.
fn made_where_missing(notes: &Notes, file: FilePath, text: &str) -> Result<(), Refusal> {
    let author = Author::Person;
    let request = CreateFileRequest {
        file: file.clone(),
        text: text.to_string(),
        author,
    };
    match create_file(&notes.workspace, &request) {
        Ok(_) => {
            let file = Some(file);
            save_file(&notes.workspace, &SaveFileRequest { file, author }).map(|_| ())
        }
        Err(Refusal::AlreadyThere { .. }) => Ok(()),
        Err(refusal) => Err(refusal),
    }
}
