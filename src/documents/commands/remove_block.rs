//! The `remove_block` command of the documents feature: takes a block out of a document.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_a_file_read;

/// The `remove_block` command: takes the block number `block` out of `document`, as a person asks.
/// The number is not given to another block, and a key that names it is refused as `NoSuchBlock`. The file
/// stays held.
///
/// All that is under the block goes with it, as one step: a note with the questions below it, and a question with its
/// answer. An answer goes with its question, and with both goes what was asked on from there (`Document::goes_with`). A block
/// of the code buffer has nothing under it.
///
/// The block is away from then on: it is not shown, and it goes on through the changes to its file. That it went
/// is a group of the document's history, which holds no edit. The next `undo` shows it again at its place in the
/// list, with the text it has by then, and only the undo after that takes back what was typed before. So
/// no undo changes the text of a block that a person took out before the person sees it again.
///
/// Its file may have edits that are not saved, also when no block of it is shown any more: `save_document` saves the
/// files of the blocks that are away too. With `(` typed into the only block of a file, and the block taken out, the
/// next save of the document writes the `(`.
///
/// The documents' lock is held from the judgment to the block's removal, so no key slips in between.
/// What is told, `BlocksChanged` with the order that is left and no block, is put in line under the same
/// lock. It waits there for `tell`, which the caller calls next.
pub fn remove_block(
    documents: &Documents,
    document: &DocumentName,
    block: BlockNumber,
) -> Result<(), DocumentsRefusal> {
    documents.held.change(document, |held| {
        without_the_blocks(documents, document, held, held.goes_with(block))
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held`, whose name is `name`, with `blocks` away as one group of its history, and the one list that is
/// told of that. `remove_all_blocks` calls it too.
pub(super) fn without_the_blocks(
    documents: &Documents,
    name: &DocumentName,
    held: &Document,
    blocks: Vec<BlockNumber>,
) -> Result<Changed<()>, DocumentsRefusal> {
    let stood = held.where_they_stand(&blocks);
    let without = blocks.iter().try_fold(held.clone(), |document, block| {
        without_one(documents, document, *block)
    })?;
    Ok(Changed {
        tells: vec![without.list_changed(name, Vec::new())],
        document: without.with_groups(|groups| groups.took_out(blocks, stood)),
        outcome: (),
    })
}

/// `document` with the block away. The block is first taken to the text its file has now, to know whether it goes with
/// a text or with none.
pub(super) fn without_one(
    documents: &Documents,
    document: Document,
    block: BlockNumber,
) -> Result<Document, DocumentsRefusal> {
    let file = document.block(block)?.file().clone();
    let (followed, text) = with_a_file_read(documents, document, &file);
    Ok(followed.with_block_away(block, text.ok().as_ref()))
}
