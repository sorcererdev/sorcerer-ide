//! The `fold_block` command of the documents feature: folds away what is under a block, or shows it again.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::folding::Fold;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;

/// What the caller asks `fold_block` to do: have what is under `block` of `document` as `fold` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub fold: Fold,
}

/// The `fold_block` command: folds away all that is under a block, or shows it again. No text changes.
///
/// What is folded away stays in the document. It is saved with it, `every_block` has it, and only the lists and the texts
/// that a window gets are without it. What was folded inside it is so still once it is shown again.
///
/// It is no step of the history. An `undo` that changes something which is folded away opens what is over that, and so do a
/// move and a block that a person makes there.
///
/// A block with nothing under it is not folded: that is refused as `NothingUnderIt`. What is told, one `BlocksChanged` with
/// the block in full and each one that came into sight, is put in line under the documents' lock. It waits there for `tell`,
/// which the caller calls next. Where it is as asked already, nothing changes and nothing is told.
pub fn fold_block(
    documents: &Documents,
    request: &FoldBlockRequest,
) -> Result<(), DocumentsRefusal> {
    documents.held.change(&request.document, |held| {
        with_it_folded(documents, held, request)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held` with the block as it is asked for, and what is told of that.
fn with_it_folded(
    documents: &Documents,
    held: &Document,
    request: &FoldBlockRequest,
) -> Result<Changed<()>, DocumentsRefusal> {
    let FoldBlockRequest {
        document: name,
        block,
        fold,
    } = request;
    if held.block(*block)?.fold() == *fold {
        return Ok(Changed {
            document: held.clone(),
            tells: Vec::new(),
            outcome: (),
        });
    }
    if *fold == Fold::Folded && held.run_of(*block) == [*block] {
        return Err(DocumentsRefusal::NothingUnderIt { block: *block });
    }
    let folded = held.clone().with_fold(*block, *fold);
    let in_full = folded.told_anew_since(&held.as_listed());
    let (document, in_full) = blocks_now(documents, folded, &in_full)?;
    Ok(Changed {
        tells: vec![document.list_changed(name, in_full)],
        document,
        outcome: (),
    })
}
