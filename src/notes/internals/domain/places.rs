//! Where the notes are.

use crate::documents::{DocumentName, DocumentsRefusal};
use crate::workspace::{FilePath, Refusal};

/// The document that shows the notes.
pub fn notes_document() -> Result<DocumentName, DocumentsRefusal> {
    DocumentName::new("notes")
}

/// The one file that the notes of an older core are in, from the root of the repository.
pub fn notes_file() -> Result<FilePath, Refusal> {
    FilePath::new(".sorcerer-ide/notes.md")
}

/// The file that has Git ignore the folder of the notes.
pub fn ignore_file() -> Result<FilePath, Refusal> {
    FilePath::new(".sorcerer-ide/.gitignore")
}
