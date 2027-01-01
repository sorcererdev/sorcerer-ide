//! The `move_block` command of the documents feature: moves a block with all that is under it.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::moving::Direction;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;

/// What the caller asks `move_block` to do: move `block` of `document` one place that way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub to: Direction,
}

/// The `move_block` command: moves a block one place up or down among those under the same block, out of the block that it is
/// under, or in under the one above it. All that is under it goes along. No text changes.
///
/// It changes what the moved block is under, and never what any other block is under. Out of a note with another question
/// below it, a question goes below that one too: else that one would be under it.
///
/// It is one step of the history. The next `undo` puts the block back behind the one that it stood behind, with all that is
/// under it by then: an answer that came meanwhile stays with its question.
///
/// Where there is no place that way it is refused as `NowhereToMove`, and nothing changes. What is told, one
/// `BlocksChanged` with each block in full that has another depth now, is put in line under the documents' lock. It waits
/// there for `tell`, which the caller calls next.
pub fn move_block(
    documents: &Documents,
    request: &MoveBlockRequest,
) -> Result<(), DocumentsRefusal> {
    documents.held.change(&request.document, |held| {
        with_it_moved(documents, held, request)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held` with the block moved as a step of its history, and what is told of that.
fn with_it_moved(
    documents: &Documents,
    held: &Document,
    request: &MoveBlockRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let moved = held.move_of(request.block, request.to)?;
    let nowhere = DocumentsRefusal::NowhereToMove {
        block: request.block,
        to: request.to,
    };
    // It is seen where it was and where it goes to.
    let in_sight = held.clone().with_in_sight(&[moved.block]);
    let there = in_sight
        .with_it_moved(moved.block, moved.to)
        .ok_or(nowhere)?
        .with_in_sight(&[moved.block]);
    let in_full = there.told_anew_since(&held.as_listed());
    let (document, in_full) = blocks_now(documents, there, &in_full)?;
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document: document.with_groups(|groups| groups.moved_a_block(moved)),
        outcome: (),
    })
}
