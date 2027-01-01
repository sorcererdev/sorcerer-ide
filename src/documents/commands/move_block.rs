//! The `move_block` command of the documents feature: moves a block, with the exchange that it is in.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::moving::Direction;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;

/// What the caller asks `move_block` to do: move `block` of `document` one place that way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub to: Direction,
}

/// The `move_block` command: has a block change places with the one above or below it. No text changes.
///
/// An exchange moves as one, whichever of its blocks is named: the question or the task, its answer and the code that it
/// changed. Nothing is ever moved into one, so a text below an exchange goes above all of it in one step.
///
/// It is one step of the history. The next `undo` puts the block back behind the one that it stood behind, with all of its
/// exchange by then: an answer that came meanwhile stays with its question.
///
/// At either end of the list it is refused as `NowhereToMove`, and nothing changes. What is told, one `BlocksChanged` with the
/// new order and no block, is put in line under the documents' lock. It waits there for `tell`, which the caller calls next.
pub fn move_block(
    documents: &Documents,
    request: &MoveBlockRequest,
) -> Result<(), DocumentsRefusal> {
    documents
        .held
        .change(&request.document, |held| with_it_moved(held, request))?;
    keep_documents(documents);
    Ok(())
}

/// The document `held` with the block moved as a step of its history, and what is told of that.
fn with_it_moved(
    held: &Document,
    request: &MoveBlockRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let moved = held.move_of(request.block, request.to)?;
    let there = held.with_it_moved(moved.block, moved.to);
    let there = there.ok_or(DocumentsRefusal::NoSuchBlock { block: moved.block })?;
    Ok(Changed {
        tells: vec![there.list_changed(&request.document, Vec::new())],
        document: there.with_groups(|groups| groups.moved_a_block(moved)),
        outcome: (),
    })
}
