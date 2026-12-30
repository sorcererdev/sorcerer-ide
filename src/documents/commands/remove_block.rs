//! The `remove_block` command of the documents feature: takes a block out of a document.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_a_file_read;
use crate::workspace::FilePath;
use crate::workspace::queries::held_unsaved::held_unsaved;

/// The `remove_block` command: takes the block number `block` out of `document`, as a person asks.
/// The number is not given to another block, and a key that names it is refused as `NoSuchBlock`. The file
/// stays held.
///
/// The block is away from then on: it is not shown, and it goes on through the changes to its file. That it went
/// is a group of the document's history, which holds no edit. The next `undo` shows it again at its place in the
/// list, with the text it has by then, and only the undo after that takes back what was typed before. So
/// no undo changes the text of a block that a person took out before the person sees it again.
///
/// The last block that is shown of a file is refused as `UnsavedEdits` while the file has edits that are not
/// saved, whoever made them and whatever the block's state: nobody would see them. With `(` typed into the
/// only block of a file, it is refused until the file is saved. With two blocks of the file, either goes at once.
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
        without_the_block(documents, document, held, block)
    })?;
    keep_documents(documents);
    Ok(())
}

/// The document `held`, whose name is `name`, with the block away, and what is told of that. The block is first
/// taken to the text its file has now, to know whether it goes with a text or with none.
fn without_the_block(
    documents: &Documents,
    name: &DocumentName,
    held: &Document,
    block: BlockNumber,
) -> Result<Changed<()>, DocumentsRefusal> {
    let file = held.block(block)?.file().clone();
    let (followed, text) = with_a_file_read(documents, held.clone(), &file);
    let without = followed.with_block_away(block, text.ok().as_ref());
    if !without.blocks().any(|shown| *shown.file() == file) {
        may_go_unseen(documents, &file)?;
    }
    Ok(Changed {
        tells: vec![without.list_changed(name, Vec::new())],
        document: without.with_groups(|groups| groups.took_out(block)),
        outcome: (),
    })
}

/// `Ok` when no block of `file` need be shown any more. Refused while it has unsaved edits.
fn may_go_unseen(documents: &Documents, file: &FilePath) -> Result<(), DocumentsRefusal> {
    if held_unsaved(&documents.workspace, file)? {
        return Err(DocumentsRefusal::UnsavedEdits { file: file.clone() });
    }
    Ok(())
}
