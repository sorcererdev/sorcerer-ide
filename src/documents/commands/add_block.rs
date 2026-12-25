//! The `add_block` command of the documents feature: adds the whole lines of a node to a
//! document as a block.

use crate::documents::internals::domain::block::BlockNow;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::queries::file_text::file_text;
use crate::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use crate::workspace::{FilePath, HeldNode};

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
/// The node is checked as `replace_node` checks it, so one that changed since it was read is
/// refused as `Workspace(NodeChanged)`. `now` in version A of `fixed_clock.rs` (node 106) is
/// lines 35 to 37; node 0 is the whole file, lines 1 to 38. A block that would overlap one
/// already there is refused, naming that block, and so is one whose file has a block that is
/// behind or cannot be read (`BlockBehind`), checked first. A refused block adds nothing.
///
/// The documents' lock is held from the check to the block's place in the list, so two blocks
/// added at once get two numbers and cannot overlap.
pub fn add_block(
    documents: &Documents,
    request: &AddBlockRequest,
) -> Result<BlockNow, DocumentsRefusal> {
    documents.held.change(&request.document, |document| {
        with_the_block(documents, document, request)
    })
}

/// The document with the new block, and the block as it is now.
fn with_the_block(
    documents: &Documents,
    document: &Document,
    request: &AddBlockRequest,
) -> Result<(Document, BlockNow), DocumentsRefusal> {
    let text = file_text(&documents.workspace, &request.file);
    document.caught_up_with(&request.file, &text)?;
    let lines_request = WholeLinesRequest {
        file: request.file.clone(),
        node: request.node.clone(),
    };
    let measured = whole_lines(&documents.workspace, &lines_request)?;
    let (changed, block) = document.with_block(request.file.clone(), measured, request.place)?;
    let now = block.now(&file_text(&documents.workspace, &request.file))?;
    Ok((changed, now))
}
