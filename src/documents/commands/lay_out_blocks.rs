//! The `lay_out_blocks` command of the documents feature: has a document show these whole files and nothing else, with no
//! history.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::Role;
use crate::documents::main::Documents;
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
    pub file: FilePath,
    pub role: Role,
}

/// The `lay_out_blocks` command: has a document show these whole files, in this order, and nothing else. It is how a
/// document begins, as where the notes of an older core become blocks.
///
/// The document has no history then: no undo brings back a block from before, and those that were away are forgotten too.
/// Their files are left as they are. The numbers go on, so no number names two blocks.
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
    let mut document = document.with_no_blocks();
    let mut in_full = Vec::new();
    for LaidOut { file, role } in &request.blocks {
        let opened = open_whole_file(&documents.workspace, file)?;
        let placed = document.with_block(
            file.clone(),
            opened.lines,
            &opened.text,
            Place::Bottom,
            BlocksInside::AreInTheWay,
        )?;
        let Placed::New(with_it, block) = placed else {
            continue;
        };
        let with_it = with_it.with_role(block, role);
        in_full.push(with_it.block(block)?.read_in(&opened.text));
        document = with_it;
    }
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document,
        outcome: (),
    })
}
