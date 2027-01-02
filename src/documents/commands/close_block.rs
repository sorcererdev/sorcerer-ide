//! The `close_block` command of the documents feature: closes a block to its header, or opens it again.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::closing::Shut;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;

/// What the caller asks `close_block` to do: have `block` of `document` be as `shut` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub shut: Shut,
}

/// The `close_block` command: closes a block to its header, or opens it again. No text changes, and no other block does.
///
/// A closed block stays in every list, with its text. It is saved with the document, and an agent is told of it.
///
/// It is no step of the history. An `undo` that changes the text of a closed block opens it, and one that only moves it or
/// brings it back leaves it closed.
///
/// Any block with a role can be closed. One of the code buffer has no header to close to, and is refused as `HasNoRole`.
/// What is told, one `BlocksChanged` with the block in full, is put in line under the documents' lock. It waits there for
/// `tell`, which the caller calls next. Where it is as asked already, nothing changes and nothing is told.
pub fn close_block(
    documents: &Documents,
    request: &CloseBlockRequest,
) -> Result<(), DocumentsRefusal> {
    documents.held.change(&request.document, |held| {
        with_it_shut(documents, held, request)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held` with the block as it is asked for, and what is told of that.
fn with_it_shut(
    documents: &Documents,
    held: &Document,
    request: &CloseBlockRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let CloseBlockRequest {
        document: name,
        block: number,
        shut,
    } = request;
    let block: &Block = held.block(*number)?;
    if block.role().is_none() {
        return Err(DocumentsRefusal::HasNoRole { block: *number });
    }
    if block.shut() == *shut {
        return Ok(Changed {
            document: held.clone(),
            tells: Vec::new(),
            outcome: (),
        });
    }
    let shut = held.clone().with_shut(*number, *shut);
    let (document, in_full) = blocks_now(documents, shut, &[*number])?;
    Ok(Changed {
        tells: vec![document.list_changed(name, in_full)],
        document,
        outcome: (),
    })
}
