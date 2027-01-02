//! The `make_here` command of the notes feature: makes an empty block beside another one, for the person to write in.

use crate::documents::commands::add_block::{AddBlockRequest, Added, add_block};
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::{
    Asking, AskingState, Begins, BlockListed, BlockNumber, BlocksInside, Place, Role, RoleKind,
};
use crate::notes::commands::open_blocks::{list_now, make_file};
use crate::notes::internals::domain::list::ToMake;
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, FilePath};

/// What the caller asks `make_here` to do: make `what` with the cursor in the block `at`, or in none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MakeHereRequest {
    pub at: Option<BlockNumber>,
    pub what: ToMake,
}

/// The `make_here` command: makes an empty text, question or task where the person is in the notes, and gives its block.
///
/// On a text, and on code that is in no exchange, it goes right below. On a question, a task or an answer it goes below
/// the whole exchange, and a question or a task then goes on from that conversation. With the cursor in no block that
/// is shown the block goes to the end.
///
/// An empty block that nobody was asked about becomes what is made, and no other is: no empty text is left above. That is
/// no step of the history. A new block is one, and one undo takes it back.
pub fn make_here(notes: &Notes, request: &MakeHereRequest) -> Result<Added, NotesRefusal> {
    let _alone = notes.one_at_a_time();
    let list = list_now(notes)?;
    let here = request.at.and_then(|number| list.block(number));
    if let Some((block, kind)) = here.and_then(|block| turned(notes, block, request.what)) {
        return turn(notes, block, kind);
    }
    let add = AddBlockRequest {
        place: list.place_for(request.at),
        ..whole_file(make_file(notes, "", Author::Person)?)?
    };
    let role = Role {
        kind: kind_of(request.what, list.begins_at(request.at)),
    };
    let made_by = MadeBy::ThePerson;
    let request = MakeBlockRequest {
        add,
        role,
        made_by,
        inside: BlocksInside::GoAway,
    };
    Ok(make_block(&notes.documents, &request)?)
}

/// The block and its new role, if it is empty and nobody was asked about it.
fn turned<'a>(
    notes: &Notes,
    block: &'a BlockListed,
    what: ToMake,
) -> Option<(&'a BlockListed, RoleKind)> {
    let begins = match &block.role.as_ref()?.kind {
        RoleKind::Text => Begins::Anew,
        RoleKind::Question(asking) | RoleKind::Task(asking)
            if asking.state == AskingState::Open =>
        {
            asking.begins
        }
        _ => return None,
    };
    let text = file_text(&notes.workspace, &block.file).ok()?.text;
    let is_empty = text.trim().is_empty();
    is_empty.then(|| (block, kind_of(what, begins)))
}

fn turn(notes: &Notes, block: &BlockListed, kind: RoleKind) -> Result<Added, NotesRefusal> {
    let request = SetRoleRequest {
        document: notes_document()?,
        block: block.number,
        kind,
    };
    set_role(&notes.documents, &request)?;
    // Its file is shown already, so nothing is added: this gives the block as it is now.
    Ok(add_block(
        &notes.documents,
        &whole_file(block.file.clone())?,
    )?)
}

fn whole_file(file: FilePath) -> Result<AddBlockRequest, NotesRefusal> {
    Ok(AddBlockRequest {
        document: notes_document()?,
        file,
        node: None,
        at: None,
        place: Place::Bottom,
    })
}

fn kind_of(what: ToMake, begins: Begins) -> RoleKind {
    let asking = Asking {
        state: AskingState::Open,
        place: None,
        begins,
        changed: 0,
        sent: None,
        offered: Vec::new(),
    };
    match what {
        ToMake::AText => RoleKind::Text,
        ToMake::AQuestion => RoleKind::Question(asking),
        ToMake::ATask => RoleKind::Task(asking),
    }
}
