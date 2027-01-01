//! The `remove_all_blocks` command of the documents feature: takes every block out of a document at once.

use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::commands::remove_block::without_the_blocks;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;

/// The `remove_all_blocks` command: takes every block that is shown out of `document`, as a person asks, the lost and
/// the unreadable ones too. The files stay held, with what is unsaved in them.
///
/// Each block is away then, as `remove_block` has it, but all of them are one group of the document's history: the
/// next `undo` shows them again, each at its place. It is one change of the list as well, so one `BlocksChanged` with
/// the order that is left is put in line, and the caller calls `tell` next.
///
/// A question or a task that an agent is at work on stays, with what it is under and all that is under it.
///
/// Where no block is shown nothing is done: there is no group, and nothing is told.
pub fn remove_all_blocks(
    documents: &Documents,
    document: &DocumentName,
) -> Result<(), DocumentsRefusal> {
    documents.held.change(document, |held| {
        let shown = held.all_but_those_at_work();
        if shown.is_empty() {
            return Ok(Changed {
                document: held.clone(),
                tells: Vec::new(),
                outcome: (),
            });
        }
        without_the_blocks(documents, document, held, shown)
    })?;
    keep_documents(documents);
    Ok(())
}
