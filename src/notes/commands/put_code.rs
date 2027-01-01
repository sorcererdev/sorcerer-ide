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
/// On a text, and on code that is in no exchange, it goes right below. On a question, a task or an answer it goes
/// below the whole exchange and belongs to none of it, as it is the person's. With the cursor in no block that is
/// shown it goes to the end.
///
/// With `now` put on the text `the clock is read twice`, block 1, it is block 2 below that text. It is one step of the
/// history: one undo takes it out. Its file is opened, and not changed.
///
/// Code that is in the notes already stays where it is, and that block is given. Where it was closed it is opened.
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
        place: list.place_for(request.at),
    };
    let request = MakeBlockRequest {
        add,
        role: Role {
            kind: RoleKind::Code { of: None },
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
