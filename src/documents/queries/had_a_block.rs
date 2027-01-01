//! The `had_a_block` query of the documents feature: whether a document ever had a block.

use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;

/// The `had_a_block` query: whether the document `name` ever had a block, in this run of the core or in one before whose
/// store was read. A document that a window has just made by watching it never had one. One whose last block was taken out
/// did, so what it shows is what a person wants. A document that was never opened is refused as `NoSuchDocument`.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn had_a_block(documents: &Documents, name: &DocumentName) -> Result<bool, DocumentsRefusal> {
    documents
        .held
        .read(name, |document| Ok(document.had_a_block()))
}
