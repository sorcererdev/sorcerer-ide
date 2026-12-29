//! The `remove_block` command of the documents feature: takes a block out of a document.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::FilePath;
use crate::workspace::queries::held_unsaved::held_unsaved;

/// The `remove_block` command: takes the block number `block` out of `document`, as a person asks.
/// The number is not used again, and a key that names it is refused as `NoSuchBlock`. The file
/// stays held.
///
/// The last block that the document has of a file is refused as `UnsavedEdits` while the file has
/// edits that are not saved, whoever made them and whatever the block's state: nobody would see them.
/// Once it goes, every undo group of the document with an edit in the file is forgotten whole, as an
/// undo would else change a file that is not shown. A group that typed in `src/a.rs` and in
/// `notes.txt` goes with the last block of either.
///
/// While another block of the file stays, each undo group with an edit typed in the block is forgotten whole,
/// to undo and to redo. An undo would change text that nobody sees any more. The groups that typed only in
/// other blocks stay. What counts is the block that a text was typed in: a function typed below another is
/// typed in that one's block, also once it is a block of its own. A block that a finding takes out, as one that
/// was emptied, forgets nothing: nobody asked for it to go, and the undo brings its text back.
///
/// With `(` typed into the only block of a file, it is refused until the file is saved. With two blocks
/// of the file, either goes at once.
///
/// The documents' lock is held from the judgement to the block's removal, so no key slips in between.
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

/// The document `held`, whose name is `name`, without the block, and what is told of that.
fn without_the_block(
    documents: &Documents,
    name: &DocumentName,
    held: &Document,
    block: BlockNumber,
) -> Result<Changed<()>, DocumentsRefusal> {
    let file = held.block(block)?.file().clone();
    let without = held
        .without_block(block)
        .with_groups(|groups| groups.without_edits_typed_in(block));
    let kept = if without.has_a_block_of(&file) {
        without
    } else {
        without_the_last_of_its_file(documents, without, &file)?
    };
    Ok(Changed {
        tells: DocumentEvent::BlocksChanged {
            document: name.clone(),
            order: kept.order(),
            blocks: Vec::new(),
        },
        document: kept,
        outcome: (),
    })
}

/// `document`, which has no block of `file` any more, without the groups that typed in it. Refused while
/// the file has unsaved edits.
fn without_the_last_of_its_file(
    documents: &Documents,
    document: Document,
    file: &FilePath,
) -> Result<Document, DocumentsRefusal> {
    if held_unsaved(&documents.workspace, file)? {
        return Err(DocumentsRefusal::UnsavedEdits { file: file.clone() });
    }
    Ok(document.with_groups(|groups| groups.without_edits_in(file)))
}
