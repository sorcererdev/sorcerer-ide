//! The `open_document` command of the documents feature: gives a document, made empty when it
//! does not exist.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::document::DocumentNow;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::document_text;

/// The `open_document` command: the document `name` with each block as it is now, made empty
/// first when no document of that name was opened.
///
/// `main` is held from the start, so opening it gives it, with no blocks until one is added.
/// Opening `notes` the first time makes it, with no blocks. Opening `main` again after `now` was
/// added gives
/// that one block, lines 35 to 37 of `fixed_clock.rs`.
pub fn open_document(
    documents: &Documents,
    name: &DocumentName,
) -> Result<DocumentNow, DocumentsRefusal> {
    documents.held.open(name);
    keep_documents(documents);
    document_text(documents, name)
}
