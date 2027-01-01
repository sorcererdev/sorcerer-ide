//! The `save_document` command of the documents feature: saves each file of a document's blocks that
//! has unsaved edits.

use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::kernel::hash::Version;
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::queries::held_unsaved::held_unsaved;
use crate::workspace::{Author, Event, FilePath, Refusal};

/// What became of one file of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFile {
    pub file: FilePath,
    /// The version written to the disk, or why the file was not saved.
    pub outcome: Result<Version, Refusal>,
}

/// The `save_document` command: saves each file of a document's blocks that has unsaved edits, and
/// says what became of each, in the order the blocks are shown. The files that only a block which is away is
/// of come after those, if the block went since the last save: what was typed in it is saved after `space x` too.
///
/// Each file is saved on its own, once however many blocks it has, so one that is refused does not
/// stop the others. A file with nothing to save is not listed, unless its path has come to be another
/// spelling of a file, such as a link: then it is listed with that refusal.
///
/// With `(` typed in version A, and `notes.txt` changed on the disk under unsaved edits,
/// it gives version B, `769010e9`, for the first and `ChangedOnDisk` for the second.
///
/// Once the file of an away block has nothing left to save, the block waits for no save any more: the file is saved
/// again only once an undo or a redo in this document has changed the file. So it is when anybody else saves the file,
/// once `follow_changes` hears of it. What an agent does there meanwhile is left
/// to the agent, as nobody sees it here. An away block that waits for no save, and that no undo and no redo can show
/// again, and that no block stands for, is forgotten. Nothing else forgets a block that a person took out.
///
/// The blocks follow nothing here: a save changes no text, and it is announced. The whole request is
/// refused only when there is no such document, or the workspace is closed. When it closes after some
/// were saved, those are told all the same, and each of the others with `Closed`.
pub fn save_document(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
) -> Result<Vec<SavedFile>, DocumentsRefusal> {
    save_those_files(documents, document, author, |_| true)
}

/// The same for those files of the document that are `wanted`, and for no other: for the editor's own ones, the notes are
/// saved and the code that they show is not.
pub fn save_those_files(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
    wanted: impl Fn(&FilePath) -> bool,
) -> Result<Vec<SavedFile>, DocumentsRefusal> {
    documents.held.change(document, |document| {
        let files = document.files_to_save().into_iter();
        let saved: Vec<SavedFile> = files
            .filter(|file| wanted(file))
            .filter_map(|file| save(documents, file, author))
            .collect();
        match saved.first() {
            Some(first) if first.outcome == Err(Refusal::Closed) => Err(Refusal::Closed.into()),
            _ => Ok(Changed {
                document: document
                    .after_a_save(|file, _| has_nothing_to_save(documents, file))
                    .closed_to_agents(),
                tells: Vec::new(),
                outcome: saved,
            }),
        }
    })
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

/// Whether nothing of `file` is unsaved. Where that cannot be asked, as the workspace is closed, it is not said.
fn has_nothing_to_save(documents: &Documents, file: &FilePath) -> bool {
    held_unsaved(&documents.workspace, file) == Ok(false)
}
