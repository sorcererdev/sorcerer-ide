//! The `catch_up` command of the documents feature: takes the blocks of every document through the
//! changes that `follow_changes` was never given.

use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_its_files_read;

/// The `catch_up` command: takes the blocks of every document through each change to their files that
/// they have not followed. Nothing is told of those: a later `follow_changes` with one of them gives
/// nothing.
///
/// It is for a change whose announcement was lost, as when the thread that follows them fails on it.
/// Say `at` is renamed above a block of `now`, and that is never followed. The next `(` typed in `now`
/// starts from a version that the block is not at, so nothing would be told of it. After `catch_up`
/// the block is at that version, and the `(` is told as `51..51 "("`.
///
/// Whoever has read a document before does not hear of these changes, and has to read it again.
///
/// The blocks of a file that cannot be read stay where they are.
pub fn catch_up(documents: &Documents) {
    documents.held.change_each(|document| {
        let caught_up = with_its_files_read(documents, document).document;
        caught_up.with_all_told()
    });
}
