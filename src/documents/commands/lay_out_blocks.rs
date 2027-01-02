//! The `lay_out_blocks` command of the documents feature: has a document show these whole files and nothing else, with no
//! history.

use std::collections::BTreeMap;

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::Role;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;
use crate::workspace::FilePath;
use crate::workspace::commands::open_whole_file::open_whole_file;

/// What the caller asks `lay_out_blocks` to do: have `document` show `blocks`, top first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayOutBlocksRequest {
    pub document: DocumentName,
    pub blocks: Vec<LaidOut>,
}

/// A whole file that is to be a block, and what it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaidOut {
    /// What the roles of this request call it. Each block gets a number of the document, and the roles name that one then.
    pub called: BlockNumber,
    pub file: FilePath,
    pub role: Role,
}

/// The `lay_out_blocks` command: has a document show these whole files, in this order, and nothing else. It is how a
/// document begins, as where the notes of an older core become blocks.
///
/// The document has no history then: no undo brings back a block from before, and those that were away are forgotten too.
/// Their files are left as they are. The numbers go on, so no number names two blocks. With a question that is called 1 and
/// an answer of 1 in a document whose next number is 7, they are the block 7 and the answer of 7. A role that names what is
/// not in the request names nothing.
///
/// The files are opened before the documents' lock is taken, as that may read them. Where one cannot be read, all of it is
/// refused and the document stays as it was. A file that is named twice is shown once, where it was named first.
///
/// One `BlocksChanged` with every block in full is put in line under the lock. It waits there for `tell`, which the caller
/// calls next.
pub fn lay_out_blocks(
    documents: &Documents,
    request: &LayOutBlocksRequest,
) -> Result<(), DocumentsRefusal> {
    for block in &request.blocks {
        open_whole_file(&documents.workspace, &block.file)?;
    }
    documents.held.change(&request.document, |document| {
        laid_out(documents, document, request)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document with the blocks of `request` in the place of its own, and what is told of that.
fn laid_out(
    documents: &Documents,
    document: &Document,
    request: &LayOutBlocksRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let start = (document.with_no_blocks(), BTreeMap::new());
    let (placed, numbers) =
        request
            .blocks
            .iter()
            .try_fold(start, |(document, mut numbers), block| {
                let (document, number) = with_its_file(documents, document, block)?;
                numbers.insert(block.called, number);
                Ok::<_, DocumentsRefusal>((document, numbers))
            })?;
    let blocks = request.blocks.iter();
    let with_roles = blocks.fold(placed, |document, block| {
        let role = block
            .role
            .clone()
            .naming(|called| numbers.get(&called).copied());
        document.with_role(numbers[&block.called], &role)
    });
    let order = with_roles.order();
    let (document, in_full) = blocks_now(documents, with_roles, &order)?;
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document,
        outcome: (),
    })
}

/// The document with the file of `block` at its end, or as it is where a block shows that file, and the number of that block.
fn with_its_file(
    documents: &Documents,
    document: Document,
    block: &LaidOut,
) -> Result<(Document, BlockNumber), DocumentsRefusal> {
    let opened = open_whole_file(&documents.workspace, &block.file)?;
    let placed = document.with_block(
        block.file.clone(),
        opened.lines,
        &opened.text,
        Place::Bottom,
        BlocksInside::AreInTheWay,
    )?;
    Ok(match placed {
        Placed::New(with_it, number) => (*with_it, number),
        Placed::ShownAlready(number) => (document, number),
    })
}
