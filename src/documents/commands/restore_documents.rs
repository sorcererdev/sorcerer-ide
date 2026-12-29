//! The `restore_documents` command of the documents feature: puts back the documents that the last core
//! kept, and finds their blocks again.

use std::collections::BTreeSet;

use crate::documents::commands::catch_up::find_or_give_up;
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::kept_document::KeptDocument;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::FilePath;
use crate::workspace::commands::hold_file::hold_file;

/// The `restore_documents` command: puts back the documents that the last core kept, and finds their
/// blocks again. The core that serves calls it once, before anybody can reach it, and no other program
/// calls it. From then on every change is kept; until then nothing is written.
///
/// 1. Read the store. What cannot be read is set aside, and the documents start empty. The store of a newer
///    core is left where it is, and then nothing is kept in this run.
/// 2. Have the workspace hold each block's file, also one that is not there or is no text now, so that its
///    changes are announced.
/// 3. Put the documents back and find the node of each block, anywhere in its file, by its hash or else by
///    its first line. One that is not found is lost, on the lines and with the label it had. It stays in
///    the document and in the store.
/// 4. Keep what was found, if it is not as it was kept.
///
/// With `now` kept as block 1 and version A on the disk, block 1 is lines 35 to 37 again. With the file
/// gone it is lost, and a checkout that brings the file back shows it.
///
/// Nothing is told, as nobody watches yet. A second call does nothing. It is refused only when the workspace
/// is closed, and then nothing is ever written.
pub fn restore_documents(documents: &Documents) -> Result<(), DocumentsRefusal> {
    documents.store_lock.read_once(|| {
        let kept = documents.document_store.kept();
        hold_the_files_of(documents, &kept)?;
        documents.held.put_back(kept);
        for file in documents.held.files() {
            find_or_give_up(documents, &file);
        }
        documents.held.tell_nobody();
        Ok::<(), DocumentsRefusal>(())
    })?;
    keep_documents(documents);
    Ok(())
}

/// Has the workspace hold the file of each block, each file once.
fn hold_the_files_of(documents: &Documents, kept: &[KeptDocument]) -> Result<(), DocumentsRefusal> {
    let blocks = kept.iter().flat_map(|document| &document.blocks);
    let files: BTreeSet<&FilePath> = blocks.map(|block| &block.file).collect();
    for file in files {
        hold_file(&documents.workspace, file)?;
    }
    Ok(())
}
