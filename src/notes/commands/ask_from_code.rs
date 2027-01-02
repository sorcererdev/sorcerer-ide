//! The `ask_from_code` command of the notes feature: gives a task at the code, and has it stand in the notes.

use crate::documents::commands::add_block::AddBlockRequest;
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::{
    Asking, AskingState, Begins, BlockNumber, BlocksInside, Place, PlaceAsked, Role, RoleKind,
};
use crate::notes::commands::give_block::sent_with;
use crate::notes::commands::open_blocks::{make_file, open_where_nobody_has};
use crate::notes::commands::write_answers::write_each_answer;
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::internals::domain::told::text_of_a_block;
use crate::notes::main::Notes;
use crate::notes::queries::what_is_seen::what_is_seen;
use crate::tasks::commands::give_task::{GiveTaskRequest, give_task};
use crate::tasks::commands::say_its_block::say_its_block;
use crate::tasks::{Asked, Noted, Task, TasksRefusal};
use crate::workspace::Author;

/// The `ask_from_code` command: gives a task where the person is in the code, and has it stand at the end of the notes.
///
/// `make now monotonic`, given in `now`, is a task there that an agent is at work on, with the file and the lines in its role.
/// So its end is written below it, as for one that was given in the notes. Its agent is told all that the person has in the
/// editor, as for one of those ([`what_is_seen`]), and not what `request` says of that. Given where the buffer shows no code it has no
/// place.
///
/// The block comes by itself: an undo in the notes is about what the person did there. Where there are no notes yet, this is
/// the first. The task has no block where that could not be written: the agent works all the same. A
/// refusal is always of the task itself.
pub fn ask_from_code(notes: &Notes, request: &GiveTaskRequest) -> Result<Task, TasksRefusal> {
    let _alone = notes.one_at_a_time();
    let request = GiveTaskRequest {
        seen: what_is_seen(notes, None),
        ..request.clone()
    };
    let task = give_task(&notes.tasks, &request)?;
    let Ok(block) = make_its_block(notes, &task) else {
        return Ok(task);
    };
    if say_its_block(&notes.tasks, task.number, block).is_err() {
        return Ok(task);
    }
    // The task may be over before its block was there.
    write_each_answer(notes);
    let noted = Noted::In(block);
    Ok(Task { noted, ..task })
}

/// Makes the block of `task` at the end of the notes, and gives its number.
fn make_its_block(notes: &Notes, task: &Task) -> Result<BlockNumber, NotesRefusal> {
    open_where_nobody_has(notes)?;
    let text = text_of_a_block(&task.instruction);
    let add = AddBlockRequest {
        document: notes_document()?,
        file: make_file(notes, &text, Author::Person)?,
        node: None,
        at: None,
        place: Place::Bottom,
    };
    let role = its_role(task);
    let made_by = MadeBy::Itself;
    let request = MakeBlockRequest {
        add,
        role,
        made_by,
        inside: BlocksInside::GoAway,
    };
    Ok(make_block(&notes.documents, &request)?.block.number)
}

fn its_role(task: &Task) -> Role {
    let place = task.place.as_ref().map(|place| PlaceAsked {
        file: place.file.clone(),
        lines: place.lines,
    });
    let asking = Asking {
        state: AskingState::AtWork {
            since: task.given_at,
        },
        place,
        begins: Begins::Anew,
        changed: 0,
        offered: Vec::new(),
        sent: Some(sent_with(task)),
    };
    let kind = match task.asked {
        Asked::AnAnswer => RoleKind::Question(asking),
        Asked::AChange => RoleKind::Task(asking),
    };
    Role { kind }
}
