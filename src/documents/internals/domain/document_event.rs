//! What `follow_changes` tells of a document.

use crate::kernel::hash::Version;
use crate::workspace::{Author, FilePath};

use super::block_change::BlockChange;
use super::document_name::DocumentName;

/// Something that happened to a document, for whoever watches it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentEvent {
    /// The file of one of the document's blocks changed. A change to a file with two blocks in the
    /// document gives two of these.
    BlockChanged {
        document: DocumentName,
        change: BlockChange,
    },
    /// The text of `file`, at `version`, was written to the disk, as `author` asked. The document
    /// has a block of the file, and it is told once however many it has.
    FileSaved {
        document: DocumentName,
        file: FilePath,
        version: Version,
        author: Author,
    },
    /// The file of the document's block number `block` is gone from the disk, whoever took it away,
    /// so the block is lost. A file with two blocks in the document gives two of these, in the
    /// document's order.
    BlockLost { document: DocumentName, block: u64 },
}
