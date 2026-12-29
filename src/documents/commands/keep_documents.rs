//! The `keep_documents` command of the documents feature: the documents are kept for the next core. The other
//! commands of the feature end with it.

use crate::documents::main::Documents;
use crate::workspace::FilePath;
use crate::workspace::queries::held_unsaved::held_unsaved;

/// Keeps the documents as they are now, for the next core to put back. Every command that may change a
/// list, or what a block's node is found again by, ends with this, once it has let go of the documents'
/// lock: a key never waits for the disk. A key and an undo change neither: the nodes of what they typed are
/// found when the file is settled, and `follow_changes` hears of that, as it does of a save, which makes the
/// hash of what was typed worth a write.
///
/// The core that serves calls it too, after each look at the disk. Another program may have written the very
/// text that is held. The file is saved then, and no event says so.
///
/// The documents are read with the store's lock held. Of two commands that end at once the second waits
/// for the first and then reads them again, so what is written last is the latest. The documents' lock is taken
/// and let go before the workspace is asked which files are unsaved, so no key waits for that.
///
/// Nothing is written when nothing worth it changed (see `is_worth_a_write`), nor before
/// `restore_documents` has read the store.
pub fn keep_documents(documents: &Documents) {
    documents.store_lock.once_read(|| {
        let to_be_kept = documents.held.to_be_kept();
        let files = documents.held.files().into_iter();
        let unsaved = files.filter(|file| has_unsaved_edits(documents, file));
        documents
            .document_store
            .keep(&to_be_kept, &unsaved.collect());
    });
}

/// Whether `file` has edits that are not saved. A workspace that is closed does not say, and a hash that may be
/// of a text nobody saved is then no reason to write.
fn has_unsaved_edits(documents: &Documents, file: &FilePath) -> bool {
    held_unsaved(&documents.workspace, file).unwrap_or(true)
}
