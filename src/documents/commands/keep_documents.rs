//! A step that the commands of the documents feature end with: the documents are kept for the next core.

use crate::documents::main::Documents;

/// Keeps the documents as they are now, for the next core to put back. Every command that may change a
/// list, or what a block's node is found again by, ends with this, once it has let go of the documents'
/// lock: a key never waits for the disk. A key and an undo change neither: the nodes of what they typed are
/// found when the file is settled, and `follow_changes` hears of that.
///
/// The documents are read with the store's lock held. Of two commands that end at once the second waits
/// for the first and then reads them again, so what is written last is the latest.
///
/// Nothing is written when nothing worth it changed (see `is_worth_a_write`), nor before
/// `restore_documents` has read the store.
pub(super) fn keep_documents(documents: &Documents) {
    documents
        .store_lock
        .once_read(|| documents.document_store.keep(&documents.held.to_be_kept()));
}
