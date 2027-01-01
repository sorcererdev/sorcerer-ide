//! The `set_role` command of the documents feature: gives a block of a document another role.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::{Role, RoleKind};
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;

/// What the caller asks `set_role` to do: have `block` of `document` be a `kind` from now on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetRoleRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub kind: RoleKind,
}

/// The `set_role` command: gives a block another role, such as the question that an agent has just answered. It changes no
/// text, and not how deep the block is: a person may have moved it since the caller read the list.
///
/// It is no step of the history: a state is a fact, and no undo has an agent go on that has ended. What can be undone
/// and redone stays as it was.
///
/// A block that is away gets the role too, and nobody is told. A person may have taken a question out while an agent was at
/// work on it, and the undo then shows the block as it is by now.
///
/// What is told, one `BlocksChanged` with the block in full, is put in line under the documents' lock. It waits there for
/// `tell`, which the caller calls next. The role that the block has already changes nothing and tells nothing. A number that
/// the document does not have is refused as `NoSuchBlock`. So is an away block that a save forgot, as no undo can show it
/// any more: a caller that tells of an agent's end has nothing to tell there.
pub fn set_role(documents: &Documents, request: &SetRoleRequest) -> Result<(), DocumentsRefusal> {
    documents.held.change(&request.document, |held| {
        with_the_role(documents, held, request)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held` with the role on the block, and what is told of that.
fn with_the_role(
    documents: &Documents,
    held: &Document,
    request: &SetRoleRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let SetRoleRequest {
        document: name,
        block: number,
        kind,
    } = request;
    let block = held
        .shown_or_away(*number)
        .ok_or(DocumentsRefusal::NoSuchBlock { block: *number })?;
    let role = Role {
        kind: kind.clone(),
        depth: block.role().map_or(0, |role| role.depth),
    };
    let has_it_already = block.role() == Some(&role);
    let document = held.clone().with_role(*number, &role);
    if has_it_already || !block.is_shown() {
        return Ok(Changed {
            document,
            tells: Vec::new(),
            outcome: (),
        });
    }
    let (document, told) = told_in_full(documents, document, name, *number)?;
    Ok(Changed {
        document,
        tells: vec![told],
        outcome: (),
    })
}

/// The list of `document`, whose name is `name`, with the shown `block` in full as it is there now. The document has
/// followed the block's file to the text that is told.
fn told_in_full(
    documents: &Documents,
    document: Document,
    name: &DocumentName,
    block: BlockNumber,
) -> Result<(Document, DocumentEvent), DocumentsRefusal> {
    let (followed, now) = blocks_now(documents, document, &[block])?;
    let told = followed.list_changed(name, now);
    Ok((followed, told))
}
