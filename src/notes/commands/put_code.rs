//! The `put_code` command of the notes feature: puts code of the repository among the notes, as a block of its own.

use crate::documents::commands::add_block::{AddBlockRequest, Added};
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::{BlockNumber, BlocksInside, ByteInFile, DocumentsRefusal, Role, RoleKind};
use crate::notes::commands::open_blocks::list_now;
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::workspace::{FilePath, HeldNode};

/// What the caller asks `put_code` to do: show the node of `file` that `node` names, with the cursor in the block `at`, or in
/// none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutCodeRequest {
    pub at: Option<BlockNumber>,
    pub file: FilePath,
    /// `None` is the whole file as it is now.
    pub node: Option<HeldNode>,
    /// A place in those lines that is to be shown, such as a match of a search.
    pub byte: Option<ByteInFile>,
}

/// The `put_code` command: shows code where the person is in the notes, and gives its block.
///
/// On a note, and on a question or a task that is not sent, it goes below all that is under that, one deeper. On code it goes
/// below that and all under it, as deep. On what an agent is at work on or has done it goes below the whole exchange, as deep
/// as what was asked. With the cursor in no block that is shown it goes to the end.
///
/// With `now` put on the note `the clock is read twice`, block 1, it is block 2 under that note. It is one step of the
/// history: one undo takes it out. Its file is opened, and not changed.
///
/// Code that is in the notes already stays where it is, and that block is given. Where it was folded away it comes in sight.
/// Code of which the notes show only a part, as `now` where the whole `impl` is asked for, is refused as `APartIsShown`: no
/// block goes away for it.
pub fn put_code(notes: &Notes, request: &PutCodeRequest) -> Result<Added, NotesRefusal> {
    let _alone = notes.one_at_a_time();
    let list = list_now(notes)?;
    let add = AddBlockRequest {
        document: notes_document()?,
        file: request.file.clone(),
        node: request.node.clone(),
        at: request.byte.clone(),
        place: list.place_for_code(request.at),
    };
    let request = MakeBlockRequest {
        add,
        role: Role {
            kind: RoleKind::Code,
            depth: 0,
        },
        made_by: MadeBy::ThePerson,
        inside: BlocksInside::AreInTheWay,
    };
    make_block(&notes.documents, &request).map_err(in_the_notes)
}

/// The refusal in the words of the notes, where no block has a number that a person sees.
fn in_the_notes(refusal: DocumentsRefusal) -> NotesRefusal {
    match refusal {
        DocumentsRefusal::BlockOverlaps { first_line, .. } => {
            NotesRefusal::APartIsShown { first_line }
        }
        refusal => refusal.into(),
    }
}
