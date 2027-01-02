//! Why the documents feature refused a request.

use crate::workspace::Refusal;

use super::block::BlockNumber;
use super::document_name::DocumentName;
use super::groups::GroupNumber;
use super::moving::Direction;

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
    /// The document has no block of this number.
    NoSuchBlock { block: BlockNumber },
    /// `block` has no text to type in: its file is gone or cannot be read, or the block's node was not
    /// found in it, so that where the block's lines are is not known.
    BlockNotShown { block: BlockNumber },
    /// Nobody types in `block`: it is a question or a task that was sent, or an answer.
    KeptAsItIs { block: BlockNumber },
    /// An edit reaches past the end of the text that `block` had in the version it names. `58..59`
    /// does in the 58 bytes of `now`.
    OutsideTheBlock { block: BlockNumber },
    /// The file of `block` changed each time the definition in it was looked for, so nothing is known of it yet.
    /// Asking again helps.
    NotReadYet { block: BlockNumber },
    /// The lines that would go with a definition have another text than when the person was asked about it, though its
    /// node is the same: an agent has put a doc comment above it.
    DefinitionChanged,
    /// Typed edits were to go into `group`, which is not the newest group made: another was made
    /// since, or it was undone.
    GroupClosed { group: GroupNumber },
    /// No group of typed edits is left to undo.
    NothingToUndo,
    /// No group was undone since the last edit was typed, or all were redone.
    NothingToRedo,
    /// `block` took the place of no other, or none of those can be shown any more. A file that was opened whole is
    /// such a block.
    NothingToGoBackTo { block: BlockNumber },
    /// There is no place for `block` that way: nothing is above the first one to change places with.
    NowhereToMove { block: BlockNumber, to: Direction },
    /// `block` is one of the code buffer, and only a block with a role can be closed to its header.
    HasNoRole { block: BlockNumber },
    /// An agent gave no reason why the person should read a block.
    NoWhy,
    /// An agent named more than `most` blocks in one call.
    TooManyBlocks { most: usize },
    /// An agent named no block in its call.
    NoBlocksNamed,
    /// An agent has offered `most` places already, and none more is kept.
    TooManyOffered { most: usize },
    /// An agent that was started in the editor is to take no block out.
    OnlyThePerson,
    /// An agent is not to take `block` out: the cursor of a person is in it.
    PersonIsIn { block: BlockNumber },
    /// An agent is not to take `block` out: a window shows the document and has not told where its cursor is, which may be
    /// in it.
    CursorNotKnown { block: BlockNumber },
    /// A cursor was noted for a window that does not show the document `name`.
    NotShownThere { name: DocumentName },
    /// The workspace refused to read the node or its file, such as `NodeChanged` for a node
    /// that changed since it was read.
    Workspace(Refusal),
}

impl DocumentsRefusal {
    /// The refusal in plain words, as a person reads it. `NoSuchBlock` for block 2 is "the document
    /// has no block 2.", and a refusal of the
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
            DocumentsRefusal::NoSuchBlock { block } => {
                format!("the document has no block {block}.")
            }
            DocumentsRefusal::BlockNotShown { block } => {
                format!("block {block} is not shown, so nothing can be typed in it.")
            }
            DocumentsRefusal::KeptAsItIs { block } => {
                format!("block {block} is kept as it is, as what was asked and answered is.")
            }
            DocumentsRefusal::OutsideTheBlock { block } => {
                format!("the edit reaches past the end of block {block}.")
            }
            DocumentsRefusal::NotReadYet { block } => {
                format!("the file of block {block} is changing: ask again.")
            }
            DocumentsRefusal::DefinitionChanged => {
                "what goes with the definition changed since you were asked.".to_string()
            }
            DocumentsRefusal::GroupClosed { group } => {
                format!("group {group} is closed: only the newest group can be added to.")
            }
            DocumentsRefusal::NothingToUndo => "nothing to undo.".to_string(),
            DocumentsRefusal::NothingToRedo => "nothing to redo.".to_string(),
            DocumentsRefusal::NothingToGoBackTo { block } => {
                format!("block {block} took the place of nothing smaller that can be shown.")
            }
            DocumentsRefusal::NowhereToMove { to, .. } => match to {
                Direction::Up => "it is the first one there.".to_string(),
                Direction::Down => "it is the last one there.".to_string(),
            },
            DocumentsRefusal::HasNoRole { .. } => "a block of the code is not closed.".to_string(),
            DocumentsRefusal::NoWhy => "it is not said why the person should read it.".to_string(),
            DocumentsRefusal::TooManyBlocks { most } => {
                format!("one call names {most} blocks at most.")
            }
            DocumentsRefusal::NoBlocksNamed => "the call names no block.".to_string(),
            DocumentsRefusal::TooManyOffered { most } => {
                format!("{most} places are offered already, and that is the most.")
            }
            DocumentsRefusal::OnlyThePerson => {
                "only the person takes blocks out of their buffer.".to_string()
            }
            DocumentsRefusal::PersonIsIn { block } => {
                format!("a person's cursor is in block {block}.")
            }
            DocumentsRefusal::CursorNotKnown { block } => {
                format!(
                    "a person's cursor may be in block {block}: a window has not told where it is."
                )
            }
            DocumentsRefusal::NotShownThere { name } => {
                format!("this connection watches no document {name}.")
            }
            DocumentsRefusal::Workspace(refusal) => refusal.text(),
        }
    }
}

impl From<Refusal> for DocumentsRefusal {
    fn from(refusal: Refusal) -> DocumentsRefusal {
        DocumentsRefusal::Workspace(refusal)
    }
}
