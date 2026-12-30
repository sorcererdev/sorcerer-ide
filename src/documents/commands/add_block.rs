//! The `add_block` command of the documents feature: adds the whole lines of a node to a
//! document as a block, or says which block shows them already.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::Placed;
use crate::documents::internals::domain::block::{Block, BlockNow};
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::through;
use crate::workspace::commands::open_lines::{LinesOpened, open_lines};
use crate::workspace::commands::open_whole_file::open_whole_file;
use crate::workspace::main::Workspace;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::whole_lines::WholeLinesRequest;
use crate::workspace::{FilePath, HeldNode, LastChange, Refusal};

/// What the caller asks `add_block` to do: add the node of `file` that `node` names, as read
/// earlier, to `document` at `place`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBlockRequest {
    pub document: DocumentName,
    pub file: FilePath,
    /// `None` is the whole file as it is now, whatever it was when somebody read it.
    pub node: Option<HeldNode>,
    pub place: Place,
}

/// Where the lines are that were to be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// The block that shows them: a new one, or one that was there before.
    pub block: BlockNow,
    /// Whether it was there before, so that nothing was added.
    pub was_there: bool,
    /// The first byte of the lines that is no blank, counted in the text of `block`: 4 for the block of `now` in version
    /// A of `fixed_clock.rs`, and 990 in the block of the whole file.
    pub at: usize,
}

/// The `add_block` command: adds the whole lines of a node, its lead included, to a document as
/// a block with the next number, and gives the block as it is now.
///
/// Where a block shows the lines already, that one is given and nothing changes. Where the lines hold blocks of the
/// document, as those of a whole file do, the new block takes the place of those. What is only partly inside is in the way,
/// and the lines are refused as `BlockOverlaps` (see `Document::with_block`). So no text is shown twice, and no add takes a
/// text away that was shown. A refused block adds nothing.
///
/// The file is opened and stays open, so that every later change to it is announced and the block
/// can follow it, a change of the disk too (see `open_lines`). It is opened before the documents' lock is taken, as that
/// may read and parse it: the documents can be asked all the while. Under the lock it is open by then, and is measured once
/// more.
///
/// The node is checked as `replace_node` checks it, so one that changed since it was read is
/// refused as `Workspace(NodeChanged)`. `now` in version A of `fixed_clock.rs` (node 106) is
/// lines 35 to 37; node 0, and no node, is the whole file, lines 1 to 38.
///
/// The document's blocks of the file are first taken through the changes that wait, up to the text the
/// node's lines were measured in, so what overlaps is asked of blocks that are in that text. A lost block
/// is in the way of nothing, and goes away for the whole file as any other of it does.
///
/// The documents' lock is held from the check to the block's place in the list, so two blocks
/// added at once get two numbers and cannot overlap. What is told of a new block, `BlocksChanged` with
/// the document's order and that block, is put in line under the same lock. It waits there for
/// `tell`, which the caller calls next.
pub fn add_block(
    documents: &Documents,
    request: &AddBlockRequest,
) -> Result<Added, DocumentsRefusal> {
    lines_to_add(&documents.workspace, request)?;
    let added = documents.held.change(&request.document, |document| {
        with_the_lines(documents, document, request)
    })?;
    keep_documents(documents);
    Ok(added)
}

/// The document with the lines shown, what is told of that, and the block that shows them as it is now.
fn with_the_lines(
    documents: &Documents,
    document: &Document,
    request: &AddBlockRequest,
) -> Result<Changed<Added>, DocumentsRefusal> {
    let opened = lines_to_add(&documents.workspace, request)?;
    let followed = followed_to(documents, document, &request.file, opened.lines.last_change)?;
    let file = request.file.clone();
    let placed = followed.with_block(file, opened.lines.clone(), &opened.text, request.place)?;
    let (document, number, was_there) = match placed {
        Placed::New(document, number) => (*document, number, false),
        Placed::ShownAlready(number) => (followed, number, true),
    };
    let block = document.block(number)?;
    let added = Added {
        at: first_character(block, &opened),
        block: block.read_in(&opened.text),
        was_there,
    };
    let tells = if was_there {
        Vec::new()
    } else {
        vec![document.list_changed(&request.document, vec![added.block.clone()])]
    };
    Ok(Changed {
        document,
        tells,
        outcome: added,
    })
}

/// The lines of the node that `request` names, or of the whole file, which is open from then on.
fn lines_to_add(workspace: &Workspace, request: &AddBlockRequest) -> Result<LinesOpened, Refusal> {
    match &request.node {
        Some(node) => {
            let lines = WholeLinesRequest {
                file: request.file.clone(),
                node: node.clone(),
            };
            open_lines(workspace, &lines)
        }
        None => open_whole_file(workspace, &request.file),
    }
}

/// Where the first character of the lines `opened` that is no blank is in the text of `block`, which shows them.
fn first_character(block: &Block, opened: &LinesOpened) -> usize {
    let lines = &opened.text.text[opened.lines.bytes.clone()];
    let blanks = lines.len() - lines.trim_start().len();
    let shown = block.bytes_at(opened.text.version).unwrap_or_default();
    opened.lines.bytes.start - shown.start + blanks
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
