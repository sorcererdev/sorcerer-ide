//! The `open_window` command of the documents feature: notes that a window shows a document.

use crate::documents::internals::domain::cursors::WindowNumber;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::main::Documents;

/// The `open_window` command: a window shows `document` from now on, until `close_window` with the number that this gives.
/// It has not told where its cursor is, so until `note_cursor` no agent takes a block out of the document.
///
/// Call it before the window is given the document. Otherwise an agent could take a block out in between, and the window
/// begin in it.
pub fn open_window(documents: &Documents, document: &DocumentName) -> WindowNumber {
    documents.held.open_window(document)
}
