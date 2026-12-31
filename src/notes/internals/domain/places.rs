//! Where the notes are.

use crate::workspace::{FilePath, Refusal};

/// The file of the notes, from the root of the repository.
pub fn notes_file() -> Result<FilePath, Refusal> {
    FilePath::new(".sorcerer-ide/notes.md")
}

/// The file beside it that has Git ignore the folder.
pub fn ignore_file() -> Result<FilePath, Refusal> {
    FilePath::new(".sorcerer-ide/.gitignore")
}
