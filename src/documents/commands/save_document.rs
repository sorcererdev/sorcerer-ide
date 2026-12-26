//! The `save_document` command of the documents feature: saves each file of a document's blocks that
//! has unsaved edits.

use std::collections::BTreeSet;

use crate::documents::internals::domain::block::Block;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::kernel::hash::Version;
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::{Author, Event, FilePath, Refusal};

/// What became of one file of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFile {
    pub file: FilePath,
    /// The version written to the disk, or why the file was not saved.
    pub outcome: Result<Version, Refusal>,
}

/// The `save_document` command: saves each file of a document's blocks that has unsaved edits, and
/// says what became of each, in the order the blocks are shown.
///
/// Each file is saved on its own, once however many blocks it has, so one that is refused does not
/// stop the others. A file with nothing to save is not listed, unless its path has come to be another
/// spelling of a file, such as a link: then it is listed with that refusal.
///
/// With `(` typed in version A, and `notes.txt` changed on the disk under unsaved edits,
/// it gives version B, `769010e9`, for the first and `ChangedOnDisk` for the second.
///
/// The blocks follow nothing here: a save changes no text, and it is announced. The whole request is
/// refused only when there is no such document, or the workspace is closed. When it closes after some
/// were saved, those are told all the same, and each of the others with `Closed`.
pub fn save_document(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
) -> Result<Vec<SavedFile>, DocumentsRefusal> {
    documents.held.read(document, |document| {
        let files = files_of(document).into_iter();
        let saved: Vec<SavedFile> = files
            .filter_map(|file| save(documents, file, author))
            .collect();
        match saved.first() {
            Some(first) if first.outcome == Err(Refusal::Closed) => Err(Refusal::Closed.into()),
            _ => Ok(saved),
        }
    })
}

/// The files of the document's blocks, each once, in the order the blocks are shown.
fn files_of(document: &Document) -> Vec<&FilePath> {
    let mut named = BTreeSet::new();
    let files = document.blocks().iter().map(Block::file);
    files.filter(|file| named.insert(*file)).collect()
}

/// What became of `file`, or `None` when it had nothing to save.
fn save(documents: &Documents, file: &FilePath, author: Author) -> Option<SavedFile> {
    let request = SaveFileRequest {
        file: Some(file.clone()),
        author,
    };
    let outcome = match save_file(&documents.workspace, &request) {
        Ok(events) => Ok(version_saved(&events)?),
        Err(refusal) => Err(refusal),
    };
    Some(SavedFile {
        file: file.clone(),
        outcome,
    })
}

fn version_saved(events: &[Event]) -> Option<Version> {
    events.iter().find_map(|event| match event {
        Event::FileSaved { version, .. } => Some(*version),
        _ => None,
    })
}
