//! A step that the commands of the documents feature share: the nodes of the blocks of one file are found
//! again.

use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_a_file_read;
use crate::workspace::queries::marked_file::marked_file;
use crate::workspace::{FilePath, MarkedFile, NodesFound};

/// Finds the nodes of the blocks of `file` again, in every document, and puts what is to be told of that
/// in line (see `Document::found_again`).
///
/// 1. Mark the nodes of the file, with no lock held, as a key waits for the documents' lock and marking
///    takes milliseconds.
/// 2. Take that lock, and take the blocks through the changes that wait. Those are still told later.
/// 3. Ask where the blocks are in the marked file, and put them there.
///
/// Between 1 and 2 a key or an agent's command may have changed the file. The blocks are then at another
/// text than the one marked, and nothing is found: the event of that change, or of the file settled after
/// it, brings the next finding. So it is while typed edits wait, and while the file cannot be read.
pub(super) fn find_again(documents: &Documents, file: &FilePath) {
    if !documents.held.have_a_block_of(file) {
        return;
    }
    let Ok(marked) = marked_file(&documents.workspace, file) else {
        return;
    };
    documents.held.change_those_with(file, |name, document| {
        found_in(documents, &marked, file, name, document)
    });
}

/// The document with its blocks of `file` where they are in `marked`, and what is told of that. `None`
/// when the file has another text by now.
fn found_in(
    documents: &Documents,
    marked: &MarkedFile,
    file: &FilePath,
    name: &DocumentName,
    document: &Document,
) -> Option<(Document, Vec<DocumentEvent>)> {
    let (followed, text) = with_a_file_read(documents, document.clone(), file);
    let text = text.ok()?;
    let sought = followed.sought_in(file, &text);
    match marked.nodes_found(text.version, text.last_change, &sought) {
        NodesFound::NotNow => None,
        NodesFound::Found(found) => {
            let found = followed.clone().found_again(file, found);
            let told = found.told_of_the_finding(name, &followed, file, &text);
            Some((found, told))
        }
    }
}
