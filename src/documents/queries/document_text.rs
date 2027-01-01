//! The `document_text` query of the documents feature: each block of a document with its text
//! as it is now.

use std::collections::BTreeMap;

use crate::documents::internals::domain::block::{Block, BlockNow, BlockNumber};
use crate::documents::internals::domain::document::{Document, DocumentNow};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::own_changes::OwnChanges;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::queries::changes_after::ChangesAfterRequest;
use crate::workspace::queries::text_and_changes::text_and_changes;
use crate::workspace::{ChangeMade, FilePath, FileText, Refusal};

/// The `document_text` query: each block of the document `name`, top first, with its text read
/// from the workspace now.
///
/// A whole-file block of version A of `fixed_clock.rs` gives its 1,046 bytes on lines 1 to 38,
/// at version `5613ed51`. After `at` is renamed it gives the new text, unsaved, and a block of `now`
/// alone gives its 58 bytes at the new version too, also when `follow_changes` has not followed the
/// rename yet. Once the file is deleted, its block is lost. A document never opened is refused as
/// `NoSuchDocument`.
///
/// Each file is read once, so the blocks of one file are of one moment, and each block's text,
/// lines, version and last change go together. The number of the list is read with the blocks, under one
/// hold of the documents' lock, and must stay so: a window takes a push by that number.
///
/// The text is the one the core holds. A change of the disk is not in it until a command took it in, so
/// nobody reads a text here that no change was told of.
///
/// A query changes nothing and never calls a command: the document keeps its blocks where they were,
/// and `follow_changes` still tells of each change that waits. Whoever read the text has had the
/// changes up to the block's last one, and skips them.
pub fn document_text(
    documents: &Documents,
    name: &DocumentName,
) -> Result<DocumentNow, DocumentsRefusal> {
    documents
        .held
        .read(name, |document| document_now(documents, name, document))
}

fn document_now(
    documents: &Documents,
    name: &DocumentName,
    document: &Document,
) -> Result<DocumentNow, DocumentsRefusal> {
    let read = with_its_files_read(documents, document);
    let blocks = read.document.in_sight();
    Ok(DocumentNow {
        name: name.clone(),
        list: document.list(),
        blocks: blocks
            .map(|block| read.block_now(block))
            .collect::<Result<_, _>>()?,
    })
}

/// A document caught up with its files, and what the workspace answered for the text of each.
pub(in crate::documents) struct FilesRead {
    pub document: Document,
    texts: BTreeMap<FilePath, Result<FileText, Refusal>>,
}

/// A copy of `document` with each file of its blocks read, and the blocks caught up with them.
pub(in crate::documents) fn with_its_files_read(
    documents: &Documents,
    document: &Document,
) -> FilesRead {
    let files = document.files();
    let start = FilesRead {
        document: document.clone(),
        texts: BTreeMap::new(),
    };
    files
        .into_iter()
        .fold(start, |read, file| read.and(documents, file))
}

impl FilesRead {
    /// This with `file` read too (see [`with_a_file_read`]).
    fn and(mut self, documents: &Documents, file: &FilePath) -> FilesRead {
        let (document, text) = with_a_file_read(documents, self.document, file);
        self.texts.insert(file.clone(), text);
        FilesRead {
            document,
            texts: self.texts,
        }
    }

    pub fn block_now(&self, block: &Block) -> Result<BlockNow, DocumentsRefusal> {
        block.now(&self.texts[block.file()])
    }
}

/// `document` with its blocks of `file` taken through every change that led to the file's text, and that
/// text, both of one moment. When the file cannot be read the blocks stay where they were.
pub(in crate::documents) fn with_a_file_read(
    documents: &Documents,
    document: Document,
    file: &FilePath,
) -> (Document, Result<FileText, Refusal>) {
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: document.last_change_followed(file),
    };
    match text_and_changes(&documents.workspace, &request) {
        Ok(now) => (through(document, file, &now.changes), Ok(now.text)),
        Err(refusal) => (document, Err(refusal)),
    }
}

/// The shown blocks `numbers` as they are now, with `document` taken to the text that each is read in.
pub(in crate::documents) fn blocks_now(
    documents: &Documents,
    document: Document,
    numbers: &[BlockNumber],
) -> Result<(Document, Vec<BlockNow>), DocumentsRefusal> {
    let start = (document, Vec::new());
    numbers
        .iter()
        .try_fold(start, |(document, mut read), number| {
            let file = document.block(*number)?.file().clone();
            let (followed, text) = with_a_file_read(documents, document, &file);
            read.push(followed.block(*number)?.now(&text)?);
            Ok((followed, read))
        })
}

/// `document` with its blocks of `file` taken through `changes`, each as somebody else's.
pub(in crate::documents) fn through<'a>(
    document: Document,
    file: &FilePath,
    changes: impl IntoIterator<Item = &'a ChangeMade>,
) -> Document {
    let nobodys_here = OwnChanges::none(file.clone());
    let followed = Followed::starting_with(document).through(changes, &nobodys_here);
    followed.document
}
