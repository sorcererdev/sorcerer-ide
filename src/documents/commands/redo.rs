//! The `redo` command of the documents feature: makes the group of typed edits that was undone last
//! again.

use crate::documents::commands::undo::{Undone, turn_the_newest};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::groups::Way;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::Author;

/// The `redo` command: makes the group of typed edits that was undone last again, by taking back what
/// undid it. Then it is the newest group made, with the number it had.
///
/// With `(` and `)` typed into version A and undone, it gives version C again. It is refused as
/// `NothingToRedo` when nothing was undone since the last key, and in the ways `undo` is.
pub fn redo(
    documents: &Documents,
    document: &DocumentName,
    author: Author,
) -> Result<Undone, DocumentsRefusal> {
    turn_the_newest(documents, document, author, Way::Redo)
}
