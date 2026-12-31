//! What is told of a document. Whatever command it comes from, it waits in one line for `tell`.

use crate::kernel::hash::Version;
use crate::workspace::{Author, FilePath};

use super::block::{BlockNow, BlockNumber};
use super::block_change::BlockChange;
use super::document_name::DocumentName;
use super::list_number::ListNumber;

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
    /// The document's block number `block` is lost: its node is not in its file any more, or the file is
    /// gone, whoever took it away. A file with two blocks in the document that goes gives two of these, in
    /// the document's order, each with a number of its own in `list`.
    BlockLost {
        document: DocumentName,
        block: u64,
        list: ListNumber,
    },
    /// The document's blocks changed otherwise than by an edit in them. `order` has the number of each
    /// block there is now, top first. `blocks` has in full, as they were then, those that are new, were
    /// found again, are on other lines or have another label than before, or cannot be read any more. After a
    /// finding with a new number it has every block of the file, lost ones too, as that number is new in
    /// each of them. With
    /// block 2 added above block 1 the order is `[2, 1]`, and block 2 is in full. A block whose number is
    /// not in the order is no longer in the document. `list` counts these and the lost blocks together.
    BlocksChanged {
        document: DocumentName,
        list: ListNumber,
        order: Vec<BlockNumber>,
        blocks: Vec<BlockNow>,
        /// The name of the agent that asked for it, such as `task 1  show the clock`. `None` for whatever else it came of.
        by: Option<String>,
    },
}

impl DocumentEvent {
    /// This event as the next to be told after `last`, the number of the document's list, and the number
    /// that the list has then. After 2 a lost block is told with 3. An edit or a save does not change the
    /// list: it has no number, and the list keeps its own.
    pub fn numbered_after(mut self, last: ListNumber) -> (DocumentEvent, ListNumber) {
        match &mut self {
            DocumentEvent::BlockLost { list, .. } | DocumentEvent::BlocksChanged { list, .. } => {
                *list = last.next();
                (self, last.next())
            }
            DocumentEvent::BlockChanged { .. } | DocumentEvent::FileSaved { .. } => (self, last),
        }
    }
}
