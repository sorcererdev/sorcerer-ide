//! The `add_block` command of the documents feature: adds the whole lines of a node to a
//! document as a block, or says which block shows them already.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, ByteInFile, Placed};
use crate::documents::internals::domain::block::{BlockNow, BlockNumber};
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::{blocks_now, through};
use crate::workspace::commands::open_lines::{LinesOpened, open_lines};
use crate::workspace::commands::open_whole_file::open_whole_file;
use crate::workspace::main::Workspace;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::whole_lines::WholeLinesRequest;
use crate::workspace::{FilePath, FileText, HeldNode, LastChange, Refusal};

/// What the caller asks `add_block` to do: add the node of `file` that `node` names, as read
/// earlier, to `document` at `place`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBlockRequest {
    pub document: DocumentName,
    pub file: FilePath,
    /// `None` is the whole file as it is now, whatever it was when somebody read it.
    pub node: Option<HeldNode>,
    /// A place that is to be shown, in the lines of the node. `None` where any block with those lines will do.
    pub at: Option<ByteInFile>,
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
    /// A of `fixed_clock.rs`, and 990 in the block of the whole file. With a place `at` in the request it is that place.
    pub at: usize,
}

/// The `add_block` command: adds the whole lines of a node, its lead included, to a document as
/// a block with the next number, and gives the block as it is now.
///
/// Where a block shows the lines already, that one is given and nothing changes, but that one which was folded away comes
/// in sight, and the blocks that opened for it are told of. Where the lines hold blocks of the document, as those of a whole
/// file do, the new block takes the place of those. What is only partly inside is in the way,
/// and the lines are refused as `BlockOverlaps` (see `Document::with_block`). So no text is shown twice, and no add takes a
/// text away that was shown. A refused block adds nothing.
///
/// With a place `at`, a block that shows that place is given, whatever node is named, and nothing changes: a match in a file
/// typed broken never has the whole file take the place of the block that shows it. Else the lines are added as above, and
/// have to hold the place. Either way the answer says where the place is in the block. A place in another text of the file
/// is refused as `Workspace(TextChanged)`, and one that the text does not have as `Workspace(NoSuchRange)`.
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
    add_with(documents, request, BlocksInside::GoAway, |document, _| {
        document.closed_to_agents()
    })
}

/// The steps of `add_block`, and of `make_block`, which make something else of a document that has the new block: each
/// gives it in `once_placed`, with the number of that block.
pub(super) fn add_with(
    documents: &Documents,
    request: &AddBlockRequest,
    inside: BlocksInside,
    once_placed: impl FnOnce(Document, BlockNumber) -> Document,
) -> Result<Added, DocumentsRefusal> {
    lines_to_add(&documents.workspace, &request.file, request.node.as_ref())?;
    let added = documents.held.change(&request.document, |document| {
        with_the_lines(documents, document, request, inside, once_placed)
    })?;
    keep_documents(documents);
    Ok(added)
}

/// The document with the lines shown, what is told of that, and the block that shows them as it is now.
fn with_the_lines(
    documents: &Documents,
    document: &Document,
    request: &AddBlockRequest,
    inside: BlocksInside,
    once_placed: impl FnOnce(Document, BlockNumber) -> Document,
) -> Result<Changed<Added>, DocumentsRefusal> {
    let opened = lines_to_add(&documents.workspace, &request.file, request.node.as_ref())?;
    let sought = match &request.at {
        Some(at) => Some(byte_in(&opened.text, &request.file, at)?),
        None => None,
    };
    let last = opened.lines.last_change;
    let followed = followed_to(documents, document, &request.file, last)?;
    let (document, number, was_there) = match placed(&followed, request, inside, &opened, sought)? {
        Placed::New(document, number) => (once_placed(*document, number), number, false),
        Placed::ShownAlready(number) => (followed.clone().with_in_sight(&[number]), number, true),
    };
    let block = document.block(number)?;
    let shown = block.bytes_at(opened.text.version).unwrap_or_default();
    let added = Added {
        at: sought.unwrap_or_else(|| first_character(&opened)) - shown.start,
        block: block.read_in(&opened.text),
        was_there,
    };
    let (document, others) = others_told_anew(documents, document, &followed, number)?;
    // A block that was folded away has the one that was over it among the others.
    if was_there && others.is_empty() {
        return Ok(Changed {
            document,
            tells: Vec::new(),
            outcome: added,
        });
    }
    let in_full = [vec![added.block.clone()], others].concat();
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document,
        outcome: added,
    })
}

/// The blocks beside the `new` one that are in sight in `document` and were folded away in the one `before`: what was over
/// the new one is open. So is each that was folded over it.
fn others_told_anew(
    documents: &Documents,
    document: Document,
    before: &Document,
    new: BlockNumber,
) -> Result<(Document, Vec<BlockNow>), DocumentsRefusal> {
    let mut told_anew = document.told_anew_since(&before.as_listed());
    told_anew.retain(|number| *number != new);
    blocks_now(documents, document, &told_anew)
}

/// What becomes of `document`, whose blocks have followed the file to the text of `opened`: a block that shows the byte
/// `sought` already, or the lines `opened` added. Those have to hold that byte, or it is refused as `NoSuchRange`.
fn placed(
    document: &Document,
    request: &AddBlockRequest,
    inside: BlocksInside,
    opened: &LinesOpened,
    sought: Option<usize>,
) -> Result<Placed, DocumentsRefusal> {
    let file = &request.file;
    if let Some(byte) = sought {
        if let Some(shows_it) = document.block_with_the_byte(file, opened.text.version, byte) {
            return Ok(Placed::ShownAlready(shows_it));
        }
        if !opened.lines.bytes.contains(&byte) {
            return Err(Refusal::NoSuchRange { file: file.clone() }.into());
        }
    }
    let lines = opened.lines.clone();
    document.with_block(file.clone(), lines, &opened.text, request.place, inside)
}

/// The lines of `node`, or of the whole of `file`, which is open from then on. `add_blocks` calls it too.
pub(super) fn lines_to_add(
    workspace: &Workspace,
    file: &FilePath,
    node: Option<&HeldNode>,
) -> Result<LinesOpened, Refusal> {
    match node {
        Some(node) => {
            let lines = WholeLinesRequest {
                file: file.clone(),
                node: node.clone(),
            };
            open_lines(workspace, &lines)
        }
        None => open_whole_file(workspace, file),
    }
}

/// Where the first character of the lines `opened` that is no blank is in the text of the file.
fn first_character(opened: &LinesOpened) -> usize {
    let lines = &opened.text.text[opened.lines.bytes.clone()];
    opened.lines.bytes.start + lines.len() - lines.trim_start().len()
}

/// The byte `at` in the text of the file, which is `now`. Refused as `TextChanged` where it was found in another text, and
/// as `NoSuchRange` where no character begins there.
fn byte_in(now: &FileText, file: &FilePath, at: &ByteInFile) -> Result<usize, Refusal> {
    if !at.version.fits(&now.version.hash()) {
        return Err(Refusal::TextChanged { file: file.clone() });
    }
    if at.byte >= now.text.len() || !now.text.is_char_boundary(at.byte) {
        return Err(Refusal::NoSuchRange { file: file.clone() });
    }
    Ok(at.byte)
}

/// `document` with its blocks of `file` taken through the changes up to `last`, which stay to be told.
/// An agent may have changed the file since: the blocks do not follow that yet, as the new block is
/// measured in the text before it.
pub(super) fn followed_to(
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
