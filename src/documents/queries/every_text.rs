//! The `every_text` query of the documents feature: each block of a document with its text as it is now, those that are
//! folded away too.

use crate::documents::internals::domain::block::BlockNow;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_its_files_read;

/// The `every_text` query: each shown block of the document `name`, top first, with its text read from the workspace now.
/// What is folded away is among them, which `document_text` leaves out, as no window draws it. What was taken out is not.
///
/// With a question folded over its answer, `document_text` gives the question alone and this gives both. All else that is
/// said there holds here too. A document that was never opened is refused as `NoSuchDocument`.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn every_text(
    documents: &Documents,
    name: &DocumentName,
) -> Result<Vec<BlockNow>, DocumentsRefusal> {
    documents.held.read(name, |document| {
        let read = with_its_files_read(documents, document);
        let blocks = read.document.blocks();
        blocks.map(|block| read.block_now(block)).collect()
    })
}
