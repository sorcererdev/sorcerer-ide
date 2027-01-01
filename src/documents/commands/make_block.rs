//! The `make_block` command of the documents feature: adds lines to a document as a block with a role, as one step of its
//! history.

use crate::documents::commands::add_block::{AddBlockRequest, Added, add_with};
use crate::documents::internals::domain::adding::BlocksInside;
use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::Role;
use crate::documents::main::Documents;

/// What the caller asks `make_block` to do: add the lines that `add` names, as `add_block` adds them, with `role`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MakeBlockRequest {
    pub add: AddBlockRequest,
    /// Its depth is that of the place, where that says one (see `Place::LastUnder`).
    pub role: Role,
    pub made_by: MadeBy,
    /// What becomes of the blocks that show a part of the lines.
    pub inside: BlocksInside,
}

/// How a block comes to be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MadeBy {
    /// A person asked for it in this document. That is a step of its history.
    ThePerson,
    /// It comes while the person does something else, as an answer does. It is no step: what they typed is still undone
    /// first, and what they undid can be redone.
    Itself,
}

/// The `make_block` command: adds lines to a document as a block that is something in it, such as a note or a question.
///
/// All that is said of `add_block` holds here, and two things more: the new block has the role, and that it was made is one
/// step of the history. The next `undo` takes the block out, and shows those again that made way for it. Its file is left as
/// it is, and a `redo` shows the block once more, with its role.
///
/// With a note as block 1, a question made below it is block 2. Two lines are typed in it as another step. The first undo
/// takes the lines back, and the second takes block 2 out.
///
/// Where a block shows the lines already, that one is given as it is, with the role that it has, and there is no step. Where
/// blocks show a part of them, `inside` says whether those make way or the lines are refused as `BlockOverlaps`.
pub fn make_block(
    documents: &Documents,
    request: &MakeBlockRequest,
) -> Result<Added, DocumentsRefusal> {
    add_with(
        documents,
        &request.add,
        request.inside,
        |document, block| made_with(document, block, request),
    )
}

/// The document, in which `block` is new, with the role on that block and a step that made it.
fn made_with(document: Document, block: BlockNumber, request: &MakeBlockRequest) -> Document {
    let made_way = document.block(block).map(Block::stands_for);
    let made_way = made_way.unwrap_or_default().to_vec();
    let role = Role {
        kind: request.role.kind.clone(),
        depth: document
            .depth_at(request.add.place)
            .unwrap_or(request.role.depth),
    };
    let made = document.with_role(block, &role);
    match request.made_by {
        MadeBy::ThePerson => made
            .with_in_sight(&[block])
            .with_groups(|groups| groups.made_a_block(block, made_way)),
        MadeBy::Itself => made,
    }
}
