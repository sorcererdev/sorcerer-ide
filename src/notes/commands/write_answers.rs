//! The `write_answers` command of the notes feature: writes into the notes what has become of the blocks that were given.

use crate::agents::WhyFailed;
use crate::documents::commands::add_block::AddBlockRequest;
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::commands::show_code_of::{CodeToShow, ShowCodeOfRequest, show_code_of};
use crate::documents::commands::take_offered::take_offered;
use crate::documents::queries::every_block::every_block;
use crate::documents::{
    Asking, AskingState, BlockListed, BlockNumber, BlocksInside, DocumentsRefusal,
    MOST_BLOCKS_IN_A_CALL, Offered, Place, Role, RoleKind, ShownOrAway,
};
use crate::notes::commands::give_block::give_anew;
use crate::notes::commands::open_blocks::{list_now, make_file};
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::internals::domain::told::text_of_a_block;
use crate::notes::main::Notes;
use crate::review::queries::changed_by::changed_by;
use crate::review::{ChangedBy, CodeChanged};
use crate::tasks::commands::note_the_ends::note_the_ends;
use crate::tasks::commands::take_the_end::take_the_end;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Noted, State, Task, TasksRefusal, Why};
use crate::workspace::queries::events_announced::events_announced;
use crate::workspace::{Author, HeldNode};
use std::time::SystemTime;

/// The `write_answers` command: for each task that a block of the notes asks for and that is over, what the block is now,
/// and below it what the agent said last. It is called after each piece of news of the tasks, and after an undo or a redo in
/// the notes.
///
/// A question that was answered is done, and the answer is a block right below it, by the agent, that names the question.
/// One that failed says why, and one that the person stopped is open again. No cursor moves, and it is no step of the
/// history: an undo is still about what the person did last. One whose agent did not take up an earlier conversation is given
/// again at once, as one that begins anew.
///
/// What its agent changed is counted on the block, also where it failed or was stopped, and is shown as blocks of code below
/// the answer, or below the block itself where there is none. Each is closed to its header (see `show_code_of`). So that no
/// change is missed, the end is written once all that came before it was followed: nobody waits for that, and it is news of
/// the task (see `take_the_end`). Of more than 20 pieces of code the first 20 are shown, and the count has them all.
///
/// A question that was taken out keeps its end waiting until an undo shows it. Once a save has forgotten it there is nowhere
/// to write, and the answer is with the task. Each end is written once, whoever calls this at the same time.
///
/// What the agent offered to show is kept on the block too, however it ended, and is shown nowhere (see `show_offered_here`).
pub fn write_answers(notes: &Notes) {
    if !is_something_to_write(notes) {
        return;
    }
    let _alone = notes.one_at_a_time();
    write_each_answer(notes);
}

/// Asked with no lock held, so that an undo does not wait while an agent is started. What is at work on a block that was
/// given just now is told of again once it ends. One undo in many waits all the same, for as long as a program takes to start:
/// where the conversation of a follow-up is gone, and its block is given again just then.
fn is_something_to_write(notes: &Notes) -> bool {
    let tasks = tasks_now(&notes.tasks);
    let is_due = |task: &Task| matches!(task.noted, Noted::In(_)) && task.state.is_over();
    tasks.iter().any(is_due) || !blocks_nobody_works_on(notes).is_empty()
}

/// The same for a command that has the lock.
pub(super) fn write_each_answer(notes: &Notes) {
    let Ok(name) = notes_document() else {
        return;
    };
    note_the_ends(&notes.tasks, events_announced(&notes.workspace));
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
        State::Done => AskingState::Done {
            at,
            conversation: task.conversation.clone(),
        },
        State::Failed(Why::TheProgram(WhyFailed::NotTakenUp)) => {
            return begin_anew(notes, block, task);
        }
        State::Failed(why) => {
            let why = why.text();
            AskingState::Failed { at, why }
        }
        _ => AskingState::Open,
    };
    let is_done = matches!(state, AskingState::Done { .. });
    let changed = what_it_changed(notes, task);
    let left = Left {
        changed: changed.count,
        offered: what_it_offered(notes, task),
    };
    set_state(notes, block, state, left)?;
    if is_done {
        write_the_answer(notes, block.number, task)?;
    }
    show_the_code(notes, block.number, changed.code)
}

/// What the agent of `task` changed and no person has decided on. A task that failed or was stopped has some too.
fn what_it_changed(notes: &Notes, task: &Task) -> ChangedBy {
    let session = task.session;
    session.map_or_else(ChangedBy::default, |session| {
        changed_by(&notes.review, session)
    })
}

/// The code that the agent of `task` offered to show. From here on it is on the block alone.
fn what_it_offered(notes: &Notes, task: &Task) -> Vec<Offered> {
    let session = task.session;
    session.map_or_else(Vec::new, |session| take_offered(&notes.documents, session))
}

/// The conversation that `task` was to go on from is gone, and nothing was done. So its block is given again as one that
/// begins anew, which cannot fail for this. The person hears of it only where that is refused.
fn begin_anew(notes: &Notes, block: &BlockListed, task: &Task) -> Result<(), NotesRefusal> {
    match give_anew(notes, block.number, task) {
        Ok(_) => Ok(()),
        Err(refusal) => {
            let state = not_given_again(&refusal, task.ended_at);
            set_state(notes, block, state, Left::default())
        }
    }
}

/// What a block is that was to be given again and could not be. Where the core ends, or the block was taken out just now,
/// nothing is wrong with it: it is open, as any other that nobody works on.
fn not_given_again(refusal: &NotesRefusal, at: Option<SystemTime>) -> AskingState {
    match refusal {
        NotesRefusal::Tasks(TasksRefusal::Closing)
        | NotesRefusal::Documents(DocumentsRefusal::NoSuchBlock { .. }) => AskingState::Open,
        _ => AskingState::Failed {
            at,
            why: refusal.text(),
        },
    }
}

/// An agent that said nothing has no answer.
fn write_the_answer(notes: &Notes, asked: BlockNumber, task: &Task) -> Result<(), NotesRefusal> {
    let text = text_of_a_block(&task.words);
    if text.is_empty() || list_now(notes)?.block(asked).is_none() {
        return Ok(());
    }
    let author = task.session.map_or(Author::Person, Author::Session);
    let add = AddBlockRequest {
        document: notes_document()?,
        file: make_file(notes, &text, author)?,
        node: None,
        at: None,
        place: Place::Behind(asked),
    };
    let role = Role {
        kind: RoleKind::Answer { of: Some(asked) },
    };
    let request = MakeBlockRequest {
        add,
        role,
        made_by: MadeBy::Itself,
        inside: BlocksInside::GoAway,
    };
    make_block(&notes.documents, &request)?;
    Ok(())
}

/// Shows what was changed as the code of the block `of`, closed. What cannot be shown was counted all the same.
fn show_the_code(
    notes: &Notes,
    of: BlockNumber,
    code: Vec<CodeChanged>,
) -> Result<(), NotesRefusal> {
    let first = code.into_iter().take(MOST_BLOCKS_IN_A_CALL);
    let to_show = first.map(|code| CodeToShow {
        file: code.file,
        node: code.node.map(HeldNode::of),
    });
    let request = ShowCodeOfRequest {
        document: notes_document()?,
        of,
        code: to_show.collect(),
    };
    Ok(show_code_of(&notes.documents, &request)?)
}

/// What the agent of a task left behind for its block.
#[derive(Default)]
struct Left {
    /// How many definitions and files it changed.
    changed: usize,
    offered: Vec<Offered>,
}

/// Has `block` say how far it is, and what its agent has `left`.
fn set_state(
    notes: &Notes,
    block: &BlockListed,
    state: AskingState,
    left: Left,
) -> Result<(), NotesRefusal> {
    let Some(role) = block.role.as_ref() else {
        return Ok(());
    };
    let now = |asking: &Asking| Asking {
        state,
        changed: left.changed,
        offered: left.offered,
        ..asking.clone()
    };
    let kind = match &role.kind {
        RoleKind::Question(asking) => RoleKind::Question(now(asking)),
        RoleKind::Task(asking) => RoleKind::Task(now(asking)),
        RoleKind::Text | RoleKind::Answer { .. } | RoleKind::Code { .. } => return Ok(()),
    };
    let request = SetRoleRequest {
        document: notes_document()?,
        block: block.number,
        kind,
    };
    Ok(set_role(&notes.documents, &request)?)
}

/// A block whose task is gone, as 20 newer ones ended while it was away, would say for good that an agent is at work.
fn open_what_nobody_works_on(notes: &Notes) {
    for block in blocks_nobody_works_on(notes) {
        drop(set_state(notes, &block, AskingState::Open, Left::default()));
    }
}

/// The blocks that say that an agent is at work, and of which no task is one that is to be written there.
fn blocks_nobody_works_on(notes: &Notes) -> Vec<BlockListed> {
    let Ok(list) = list_now(notes) else {
        return Vec::new();
    };
    let tasks = tasks_now(&notes.tasks);
    let has_a_task = |block: &BlockListed| {
        let mut blocks = tasks.iter().map(|task| task.noted);
        blocks.any(|noted| noted == Noted::In(block.number))
    };
    let at_work = list.iter().filter(|block| says_it_is_at_work(block));
    at_work
        .filter(|block| !has_a_task(block))
        .cloned()
        .collect()
}

fn says_it_is_at_work(block: &BlockListed) -> bool {
    let kind = block.role.as_ref().map(|role| &role.kind);
    let (Some(RoleKind::Question(asking)) | Some(RoleKind::Task(asking))) = kind else {
        return false;
    };
    matches!(asking.state, AskingState::AtWork { .. })
}
