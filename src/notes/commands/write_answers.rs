//! The `write_answers` command of the notes feature: writes into the notes what has become of the blocks that were given.

use crate::documents::commands::add_block::AddBlockRequest;
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::queries::every_block::every_block;
use crate::documents::{
    Asking, AskingState, BlockListed, BlockNumber, Role, RoleKind, ShownOrAway,
};
use crate::notes::commands::open_blocks::{list_now, make_file};
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::internals::domain::told::text_of_a_block;
use crate::notes::main::Notes;
use crate::tasks::commands::take_the_end::take_the_end;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Noted, State, Task};
use crate::workspace::Author;

/// The `write_answers` command: for each task that a block of the notes asks for and that is over, what the block is now,
/// and below it what the agent said last. It is called after each piece of news of the tasks, and after an undo or a redo in
/// the notes.
///
/// A question that was answered is done, and the answer is a block below all that is under it, one deeper, by the agent.
/// One that failed says why, and one that the person stopped is open again. No cursor moves, and it is no step of the
/// history: an undo is still about what the person did last.
///
/// A question that was taken out keeps its end waiting until an undo shows it. Once a save has forgotten it there is nowhere
/// to write, and the answer is with the task. Each end is written once, whoever calls this at the same time.
pub fn write_answers(notes: &Notes) {
    let _alone = notes.one_at_a_time();
    write_each_answer(notes);
}

/// The same for a command that has the lock.
pub(super) fn write_each_answer(notes: &Notes) {
    let Ok(name) = notes_document() else {
        return;
    };
    let tasks = tasks_now(&notes.tasks);
    for task in &tasks {
        let Noted::In(number) = task.noted else {
            continue;
        };
        let Ok(blocks) = every_block(&notes.documents, &name) else {
            return;
        };
        let block = blocks.iter().find(|block| block.number == number);
        if block.is_some_and(|block| block.is == ShownOrAway::Away) {
            continue;
        }
        let over = take_the_end(&notes.tasks, task.number);
        if let (Some(task), Some(block)) = (over, block) {
            // What could not be written is with the task.
            drop(write_the_end(notes, block, &task));
        }
    }
    open_what_nobody_works_on(notes);
}

fn write_the_end(notes: &Notes, block: &BlockListed, task: &Task) -> Result<(), NotesRefusal> {
    let at = task.ended_at;
    let state = match &task.state {
        State::Done => AskingState::Done { at },
        State::Failed(why) => {
            let why = why.text();
            AskingState::Failed { at, why }
        }
        _ => AskingState::Open,
    };
    let is_done = matches!(state, AskingState::Done { .. });
    set_state(notes, block, state)?;
    if is_done {
        write_the_answer(notes, block.number, task)?;
    }
    Ok(())
}

/// An agent that said nothing has no answer.
fn write_the_answer(notes: &Notes, asked: BlockNumber, task: &Task) -> Result<(), NotesRefusal> {
    let text = text_of_a_block(&task.words);
    let spot = list_now(notes)?.spot_of_the_answer(asked);
    let Some(spot) = spot.filter(|_| !text.is_empty()) else {
        return Ok(());
    };
    let author = task.session.map_or(Author::Person, Author::Session);
    let add = AddBlockRequest {
        document: notes_document()?,
        file: make_file(notes, &text, author)?,
        node: None,
        at: None,
        place: spot.place,
    };
    let role = Role {
        kind: RoleKind::Answer,
        depth: spot.depth,
    };
    let made_by = MadeBy::Itself;
    make_block(&notes.documents, &MakeBlockRequest { add, role, made_by })?;
    Ok(())
}

fn set_state(notes: &Notes, block: &BlockListed, state: AskingState) -> Result<(), NotesRefusal> {
    let Some(role) = block.role.as_ref() else {
        return Ok(());
    };
    let now = |asking: &Asking| {
        let place = asking.place.clone();
        Asking { state, place }
    };
    let kind = match &role.kind {
        RoleKind::Question(asking) => RoleKind::Question(now(asking)),
        RoleKind::Task(asking) => RoleKind::Task(now(asking)),
        RoleKind::Note | RoleKind::Answer | RoleKind::Code => return Ok(()),
    };
    let depth = role.depth;
    let request = SetRoleRequest {
        document: notes_document()?,
        block: block.number,
        role: Role { kind, depth },
    };
    Ok(set_role(&notes.documents, &request)?)
}

/// A block whose task is gone, as 20 newer ones ended while it was away, would say for good that an agent is at work.
fn open_what_nobody_works_on(notes: &Notes) {
    let Ok(list) = list_now(notes) else {
        return;
    };
    let tasks = tasks_now(&notes.tasks);
    let has_a_task = |block: &BlockListed| {
        let mut blocks = tasks.iter().map(|task| task.noted);
        blocks.any(|noted| noted == Noted::In(block.number))
    };
    for block in list.iter().filter(|block| says_it_is_at_work(block)) {
        if !has_a_task(block) {
            drop(set_state(notes, block, AskingState::Open));
        }
    }
}

fn says_it_is_at_work(block: &BlockListed) -> bool {
    let kind = block.role.as_ref().map(|role| &role.kind);
    let (Some(RoleKind::Question(asking)) | Some(RoleKind::Task(asking))) = kind else {
        return false;
    };
    matches!(asking.state, AskingState::AtWork { .. })
}
