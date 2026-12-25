//! Why the documents feature refused a request.

use crate::workspace::Refusal;

use super::block::BlockNumber;
use super::document_name::DocumentName;

/// Why a request to the documents feature was refused. Nothing is changed by a refused request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentsRefusal {
    /// The name is not 1 to 64 of `a` to `z`, `0` to `9`, `_` and `-`, as `Main!` is not.
    BadName { name: String },
    /// No document of this name was opened.
    NoSuchDocument { name: DocumentName },
    /// The node shares a byte with `block`, which is already in the document, or one of the two
    /// is the whole file. `kind` and `first_line` are that block's label: `file` and
    /// `//! The fixed clock: the test double of the clock port.` for a block of the whole of
    /// version A of `fixed_clock.rs`.
    BlockOverlaps {
        block: BlockNumber,
        kind: String,
        first_line: String,
    },
    /// `block`, of the same file, is behind: its file is at another version than the one its
    /// lines were measured in, so where they are now is not known and an overlap cannot be ruled
    /// out.
    BlockBehind { block: BlockNumber },
    /// The workspace refused to read the node or its file, such as `NodeChanged` for a node
    /// that changed since it was read.
    Workspace(Refusal),
}

impl DocumentsRefusal {
    /// The refusal in plain words, as a person reads it. `BlockBehind` for block 2 is "block 2
    /// of that file is behind its file, so an overlap cannot be ruled out.", and a refusal of the
    /// workspace is its own text, such as "no such file: src/nothing.rs.".
    pub fn text(&self) -> String {
        match self {
            DocumentsRefusal::BadName { name } => format!(
                "`{name}` is not a document name: use 1 to {} of a-z, 0-9, `_` and `-`.",
                DocumentName::LONGEST
            ),
            DocumentsRefusal::NoSuchDocument { name } => format!("no such document: {name}."),
            DocumentsRefusal::BlockOverlaps {
                block,
                kind,
                first_line,
            } => format!("the node overlaps block {block}, {kind} `{first_line}`."),
            DocumentsRefusal::BlockBehind { block } => format!(
                "block {block} of that file is behind its file, so an overlap cannot be ruled out."
            ),
            DocumentsRefusal::Workspace(refusal) => refusal.text(),
        }
    }
}

impl From<Refusal> for DocumentsRefusal {
    fn from(refusal: Refusal) -> DocumentsRefusal {
        DocumentsRefusal::Workspace(refusal)
    }
}
