//! The `give_block` command of the notes feature: gives a question or a task of the notes to an agent.

use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::{Asking, AskingState, BlockListed, BlockNumber, DocumentsRefusal, RoleKind};
use crate::notes::commands::open_blocks::{list_now, save};
use crate::notes::commands::write_answers::write_each_answer;
use crate::notes::internals::domain::list::NotesList;
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::internals::domain::told::{ToldBlock, notes_told};
use crate::notes::main::Notes;
use crate::tasks::commands::give_task::{About, GiveTaskRequest, give_task};
use crate::tasks::commands::say_its_block::say_its_block;
use crate::tasks::commands::stop_task::stop_task;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Asked, Noted, Task};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, FilePath};

/// The `give_block` command: starts an agent on the question or the task that is the block `number` of the notes.
///
/// 1. Write what became of the tasks that are over, so that the block is what it says.
/// 2. Give its text as it is now, with what stands above it, the nearest first, 8 KiB of that at most. To a question the
///    agent can only read and show code.
/// 3. Have the block say that an agent is at work, and since when. Its end is written there.
/// 4. Save the block. No text is changed.
///
/// One that was made on an exchange (`Begins::FromAbove`) goes on from the conversation of what was asked above it, and is
/// told what the notes say since. Where there is none yet, as an agent is at work on that, nobody waits: it begins anew.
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
    let task = given.start(notes, instruction, given.about(notes, &list))?;
    write_each_answer(notes);
    // One that cannot be saved stays unsaved, and the person is told of that as for any other file.
    drop(save(notes, &given.file, Author::Person));
    let noted = Noted::In(number);
    Ok(Task { noted, ..task })
}

/// Gives the block `number` once more, whose agent did not take up the conversation that it was to go on from: now in a new
/// one, with all that stands above it. What is asked is what was sent with `refused`, and not what was typed in the block since.
/// The block says all along that an agent is at work.
pub(super) fn give_anew(
    notes: &Notes,
    number: BlockNumber,
    refused: &Task,
) -> Result<Task, NotesRefusal> {
    let list = list_now(notes)?;
    let given = Given::of(&list, number)?;
    let instruction = refused.instruction.clone();
    given.start(notes, instruction, given.about_all_above(notes, &list))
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
            RoleKind::Note | RoleKind::Answer | RoleKind::Code => {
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
        about: About,
    ) -> Result<Task, NotesRefusal> {
        let request = GiveTaskRequest {
            place: None,
            instruction,
            asked: self.asked,
            about,
        };
        let task = give_task(&notes.tasks, &request)?;
        if let Err(refusal) = say_it_is_at_work(notes, self, &task) {
            // Nobody would hear of its end in the notes.
            drop(stop_task(&notes.tasks, task.number));
            return Err(refusal);
        }
        Ok(task)
    }

    /// The conversation that it goes on from with what the notes say since, or all that stands above it.
    fn about(&self, notes: &Notes, list: &NotesList) -> About {
        match list.goes_on_from(self.number) {
            Some((from, conversation)) => About::GoingOn {
                conversation: conversation.clone(),
                since: told(notes, list.since(from, self.number)),
            },
            None => self.about_all_above(notes, list),
        }
    }

    fn about_all_above(&self, notes: &Notes, list: &NotesList) -> About {
        About::TheNotesAbove(told(notes, list.above(self.number)))
    }

    fn at_work(&self, task: &Task) -> RoleKind {
        let asking = Asking {
            state: AskingState::AtWork {
                since: task.given_at,
            },
            // What the one before it changed is not what this one does.
            changed: 0,
            ..self.asking.clone()
        };
        match self.asked {
            Asked::AnAnswer => RoleKind::Question(asking),
            Asked::AChange => RoleKind::Task(asking),
        }
    }
}

/// What an agent is told of `blocks`, which come the nearest first.
fn told<'a>(notes: &Notes, blocks: impl Iterator<Item = &'a BlockListed>) -> String {
    // A block whose file cannot be read now has nothing to tell.
    let text_of = |file: &FilePath| {
        let read = file_text(&notes.workspace, file);
        read.map_or_else(|_| String::new(), |read| read.text)
    };
    notes_told(blocks.map(|block| ToldBlock::of(block, || text_of(&block.file))))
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
