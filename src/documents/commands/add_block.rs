//! The `add_block` command of the documents feature: adds the whole lines of a node to a
//! document as a block.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNow;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::list_number::ListNumber;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::through;
use crate::workspace::commands::open_lines::open_lines;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::whole_lines::WholeLinesRequest;
use crate::workspace::{FilePath, HeldNode, LastChange};

/// What the caller asks `add_block` to do: add the node of `file` that `node` names, as read
/// earlier, to `document` at `place`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBlockRequest {
    pub document: DocumentName,
    pub file: FilePath,
    pub node: HeldNode,
    pub place: Place,
}

/// The `add_block` command: adds the whole lines of a node, its lead included, to a document as
/// a block with the next number, and gives the block as it is now.
///
/// The file is opened and stays open, so that every later change to it is announced and the block
/// can follow it, a change of the disk too (see `open_lines`).
///
/// The node is checked as `replace_node` checks it, so one that changed since it was read is
/// refused as `Workspace(NodeChanged)`. `now` in version A of `fixed_clock.rs` (node 106) is
/// lines 35 to 37; node 0 is the whole file, lines 1 to 38. A block that would overlap one
/// already there is refused, naming that block. A refused block adds nothing.
///
/// The document's blocks of the file are first taken through the changes that wait, up to the text the
/// node's lines were measured in, so what overlaps is asked of blocks that are in that text. A lost block
/// is in the way of nothing but the whole file.
///
/// The documents' lock is held from the check to the block's place in the list, so two blocks
/// added at once get two numbers and cannot overlap. What is told of a new block, `BlocksChanged` with
/// the document's order and that block, is put in line under the same lock. It waits there for
/// `tell`, which the caller calls next.
pub fn add_block(
    documents: &Documents,
    request: &AddBlockRequest,
) -> Result<BlockNow, DocumentsRefusal> {
    let added = documents.held.change(&request.document, |document| {
        with_the_block(documents, document, request)
    })?;
    keep_documents(documents);
    Ok(added)
}

/// The document with the new block, what is told of that, and the block as it is now.
fn with_the_block(
    documents: &Documents,
    document: &Document,
    request: &AddBlockRequest,
) -> Result<Changed<BlockNow>, DocumentsRefusal> {
    let lines_request = WholeLinesRequest {
        file: request.file.clone(),
        node: request.node.clone(),
    };
    let opened = open_lines(&documents.workspace, &lines_request)?;
    let followed = followed_to(documents, document, &request.file, opened.lines.last_change)?;
    let (changed, block) =
        followed.with_block(request.file.clone(), opened.lines, request.place)?;
    let now = block.read_in(&opened.text);
    Ok(Changed {
        tells: DocumentEvent::BlocksChanged {
            document: request.document.clone(),
            list: ListNumber::default(),
            order: changed.order(),
            blocks: vec![now.clone()],
        },
        document: changed,
        outcome: now,
    })
}

/// `document` with its blocks of `file` taken through the changes up to `last`, which stay to be told.
/// An agent may have changed the file since: the blocks do not follow that yet, as the new block is
/// measured in the text before it.
fn followed_to(
    documents: &Documents,
    document: &Document,
    file: &FilePath,
    last: LastChange,
) -> Result<Document, DocumentsRefusal> {
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: document.last_change_followed(file),
    };
    let after = changes_after(&documents.workspace, &request)?;
    let up_to_it = after.changes.iter().filter(|it| last.holds(it.number));
    Ok(through(document.clone(), file, up_to_it))
}
