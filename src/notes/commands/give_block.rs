//! The `give_block` command of the notes feature: gives a question or a task of the notes to an agent.

use crate::agents::ConversationId;
use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::{Asking, AskingState, BlockNumber, DocumentsRefusal, RoleKind, Sent};
use crate::notes::commands::open_blocks::{list_now, save};
use crate::notes::commands::write_answers::write_each_answer;
use crate::notes::internals::domain::list::NotesList;
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::notes::queries::what_is_seen::what_is_seen;
use crate::tasks::commands::give_task::{GiveTaskRequest, give_task};
use crate::tasks::commands::say_its_block::say_its_block;
use crate::tasks::commands::stop_task::stop_task;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Asked, Noted, Task};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, FilePath};

/// The `give_block` command: starts an agent on the question or the task that is the block `number` of the notes.
///
/// 1. Write what became of the tasks that are over, so that the block is what it says.
/// 2. Give its text as it is now, with all that the person has in the editor ([`what_is_seen`]). To a question the
///    agent can only read and show code.
/// 3. Have the block say that an agent is at work, and since when. Its end is written there.
/// 4. Save the block. No text is changed.
///
/// One that was made on an exchange (`Begins::From`) goes on from the conversation of what was asked there, and is
/// told what the person has in the editor all the same, as it is now. Where there is none yet, as an agent is at work on
/// that, nobody waits: it begins anew.
///
/// A block that is open or failed can be given. A second press while the agent is at work is refused (`AtWork`), as is one
/// that is done (`DoneAlready`) and one that asks for nothing (`AsksForNothing`).
pub fn give_block(notes: &Notes, number: BlockNumber) -> Result<Task, NotesRefusal> {
    let _alone = notes.one_at_a_time();
    write_each_answer(notes);
    let list = list_now(notes)?;
    let given = Given::of(&list, number)?;
    given.may_be_given(notes)?;
    let instruction = file_text(&notes.workspace, &given.file)?.text;
    let task = given.start(notes, instruction, list.goes_on_from(number).cloned())?;
    write_each_answer(notes);
    // One that cannot be saved stays unsaved, and the person is told of that as for any other file.
    drop(save(notes, &given.file, Author::Person));
    let noted = Noted::In(number);
    Ok(Task { noted, ..task })
}

/// Gives the block `number` once more, whose agent did not take up the conversation that it was to go on from: now in a new
/// one, with all that the person has in the editor by then. What is asked is what was sent with `refused`, and not what was
/// typed in the block since.
/// The block says all along that an agent is at work.
pub(super) fn give_anew(
    notes: &Notes,
    number: BlockNumber,
    refused: &Task,
) -> Result<Task, NotesRefusal> {
    let list = list_now(notes)?;
    let given = Given::of(&list, number)?;
    given.start(notes, refused.instruction.clone(), None)
}

/// A block that may be given.
struct Given {
    number: BlockNumber,
    file: FilePath,
    asked: Asked,
    asking: Asking,
}

impl Given {
    fn of(list: &NotesList, number: BlockNumber) -> Result<Given, NotesRefusal> {
        let block = list.block(number);
        let block = block.ok_or(DocumentsRefusal::NoSuchBlock { block: number })?;
        let role = block.role.clone().ok_or(NotesRefusal::AsksForNothing)?;
        let (asked, asking) = match role.kind {
            RoleKind::Question(asking) => (Asked::AnAnswer, asking),
            RoleKind::Task(asking) => (Asked::AChange, asking),
            RoleKind::Text | RoleKind::Answer { .. } | RoleKind::Code { .. } => {
                return Err(NotesRefusal::AsksForNothing);
            }
        };
        Ok(Given {
            number,
            file: block.file.clone(),
            asked,
            asking,
        })
    }

    /// Whether a person may give it as it is now.
    fn may_be_given(&self, notes: &Notes) -> Result<(), NotesRefusal> {
        match self.asking.state {
            AskingState::Open | AskingState::Failed { .. } => Ok(()),
            AskingState::Done { .. } => Err(NotesRefusal::DoneAlready),
            AskingState::AtWork { .. } => {
                let task = task_of(notes, self.number);
                Err(NotesRefusal::AtWork { task })
            }
        }
    }

    /// Starts its agent, and has the block say so.
    fn start(
        &self,
        notes: &Notes,
        instruction: String,
        goes_on_from: Option<ConversationId>,
    ) -> Result<Task, NotesRefusal> {
        let request = GiveTaskRequest {
            place: None,
            instruction,
            asked: self.asked,
            seen: what_is_seen(notes, Some(self.number)),
            goes_on_from,
        };
        let task = give_task(&notes.tasks, &request)?;
        if let Err(refusal) = say_it_is_at_work(notes, self, &task) {
            // Nobody would hear of its end in the notes.
            drop(stop_task(&notes.tasks, task.number));
            return Err(refusal);
        }
        Ok(task)
    }

    fn at_work(&self, task: &Task) -> RoleKind {
        let asking = Asking {
            state: AskingState::AtWork {
                since: task.given_at,
            },
            // What the one before it changed and offered is not what this one does.
            changed: 0,
            offered: Vec::new(),
            sent: Some(sent_with(task)),
            ..self.asking.clone()
        };
        match self.asked {
            Asked::AnAnswer => RoleKind::Question(asking),
            Asked::AChange => RoleKind::Task(asking),
        }
    }
}

/// How much the agent of `task` was told, for its block.
pub(super) fn sent_with(task: &Task) -> Sent {
    Sent {
        bytes: task.told_bytes,
        at: task.given_at,
    }
}

/// The newest one.
fn task_of(notes: &Notes, block: BlockNumber) -> u64 {
    let tasks = tasks_now(&notes.tasks);
    let its_own = tasks.iter().rfind(|task| task.noted.block() == Some(block));
    its_own.map_or(0, |task| task.number.0)
}

fn say_it_is_at_work(notes: &Notes, given: &Given, task: &Task) -> Result<(), NotesRefusal> {
    let request = SetRoleRequest {
        document: notes_document()?,
        block: given.number,
        kind: given.at_work(task),
    };
    set_role(&notes.documents, &request)?;
    Ok(say_its_block(&notes.tasks, task.number, given.number)?)
}
