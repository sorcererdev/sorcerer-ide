//! The `document_text` query of the documents feature: each block of a document with its text
//! as it is now.

use crate::documents::internals::domain::block::{Block, BlockNow};
use crate::documents::internals::domain::document::{Document, DocumentNow};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::queries::file_text::file_text;

/// The `document_text` query: each block of the document `name`, top first, with its text read
/// from the workspace now.
///
/// A whole-file block of version A of `fixed_clock.rs` gives its 1,046 bytes on lines 1 to 38,
/// at version `5613ed51`. After `at` is renamed it gives the new text, unsaved, while a block of
/// `now` alone is behind, with no text, until `follow_changes` has followed the change; then it is
/// shown at the new version. Once the file is deleted, its block is lost. A document
/// never opened is refused as `NoSuchDocument`.
///
/// A query changes nothing and never calls a command.
pub fn document_text(
    documents: &Documents,
    name: &DocumentName,
) -> Result<DocumentNow, DocumentsRefusal> {
    documents
        .held
        .read(name, |document| document_now(documents, name, document))
}

fn document_now(
    documents: &Documents,
    name: &DocumentName,
    document: &Document,
) -> Result<DocumentNow, DocumentsRefusal> {
    let blocks = document
        .blocks()
        .iter()
        .map(|block| block_now(documents, block))
        .collect::<Result<_, _>>()?;
    Ok(DocumentNow {
        name: name.clone(),
        blocks,
    })
}

fn block_now(documents: &Documents, block: &Block) -> Result<BlockNow, DocumentsRefusal> {
    block.now(&file_text(&documents.workspace, block.file()))
}
