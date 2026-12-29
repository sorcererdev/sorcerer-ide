//! The `catch_up` command of the documents feature: takes the blocks of every document through the
//! changes that `follow_changes` was never given, and finds their nodes again.

use crate::documents::commands::find_again::find_again;
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::{with_a_file_read, with_its_files_read};
use crate::workspace::{FilePath, Refusal};

/// The `catch_up` command: takes the blocks of every document through each change to their files that
/// they have not followed. Nothing is told of those: a later `follow_changes` with one of them gives
/// nothing. Then it finds the nodes of all blocks again.
///
/// It is for a change whose announcement was lost, as when the thread that follows them fails on it.
/// Say `at` is renamed above a block of `now`, and that is never followed. The next `(` typed in `now`
/// starts from a version that the block is not at, so nothing would be told of it. After `catch_up`
/// the block is at that version, and the `(` is told as `51..51 "("`.
///
/// Whoever has read a document before does not hear of these changes, and has to read it again. What the
/// finding then changes waits for `tell`, as ever: a block that is new, went or is found again. The
/// blocks of a file that is gone or cannot be read are told as `follow_changes` tells them.
pub fn catch_up(documents: &Documents) {
    documents.held.change_each(|document| {
        let caught_up = with_its_files_read(documents, document).document;
        caught_up.with_all_told()
    });
    for file in documents.held.files() {
        find_or_give_up(documents, &file);
    }
    keep_documents(documents);
}

/// Finds the nodes of the blocks of `file` again. When there is no text to find them in, its blocks are
/// lost or unreadable.
pub(super) fn find_or_give_up(documents: &Documents, file: &FilePath) {
    find_again(documents, file);
    give_up_what_cannot_be_read(documents, file);
}

/// Loses the blocks of `file` when it is not there, and makes them unreadable when its bytes are no text.
fn give_up_what_cannot_be_read(documents: &Documents, file: &FilePath) {
    documents.held.change_those_with(file, |name, document| {
        let (_, text) = with_a_file_read(documents, document.clone(), file);
        match text {
            Ok(_) | Err(Refusal::Closed) => None,
            Err(Refusal::NotUtf8 { .. }) => Some(document.with_its_file_unreadable(name, file)),
            Err(_) => Some(document.with_its_file_gone(name, file)),
        }
    });
}
