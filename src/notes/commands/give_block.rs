//! The `give_block` command of the notes feature: gives a question or a task of the notes to an agent.

use crate::documents::commands::set_role::{SetRoleRequest, set_role};
use crate::documents::{
    Asking, AskingState, BlockListed, BlockNumber, DocumentsRefusal, Role, RoleKind,
};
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
/// A block that is open or failed can be given. A second press while the agent is at work is refused (`AtWork`), as is one
/// that is done (`DoneAlready`) and one that asks for nothing (`AsksForNothing`).
pub fn give_block(notes: &Notes, number: BlockNumber) -> Result<Task, NotesRefusal> {
    let _alone = notes.one_at_a_time();
    write_each_answer(notes);
    let list = list_now(notes)?;
    let block = list.block(number);
    let block = block.ok_or(DocumentsRefusal::NoSuchBlock { block: number })?;
    let given = Given::of(notes, block)?;
    let task = give_task(&notes.tasks, &given.to_the_agent(notes, &list)?)?;
    if let Err(refusal) = say_it_is_at_work(notes, &given, &task) {
        // Nobody would hear of its end in the notes.
        drop(stop_task(&notes.tasks, task.number));
        return Err(refusal);
    }
    write_each_answer(notes);
    // One that cannot be saved stays unsaved, and the person is told of that as for any other file.
    drop(save(notes, &given.file, Author::Person));
    let noted = Noted::In(number);
    Ok(Task { noted, ..task })
}

/// A block that may be given.
struct Given {
    number: BlockNumber,
    file: FilePath,
    depth: usize,
    asked: Asked,
    asking: Asking,
}

impl Given {
    fn of(notes: &Notes, block: &BlockListed) -> Result<Given, NotesRefusal> {
        let role = block.role.clone().ok_or(NotesRefusal::AsksForNothing)?;
        let (asked, asking) = match role.kind {
            RoleKind::Question(asking) => (Asked::AnAnswer, asking),
            RoleKind::Task(asking) => (Asked::AChange, asking),
            RoleKind::Note | RoleKind::Answer | RoleKind::Code => {
                return Err(NotesRefusal::AsksForNothing);
            }
        };
        match asking.state {
            AskingState::Open | AskingState::Failed { .. } => {}
            AskingState::Done { .. } => return Err(NotesRefusal::DoneAlready),
            AskingState::AtWork { .. } => {
                let task = task_of(notes, block.number);
                return Err(NotesRefusal::AtWork { task });
            }
        }
        Ok(Given {
            number: block.number,
            file: block.file.clone(),
            depth: role.depth,
            asked,
            asking,
        })
    }

    fn to_the_agent(
        &self,
        notes: &Notes,
        list: &NotesList,
    ) -> Result<GiveTaskRequest, NotesRefusal> {
        let text_of = |file: &FilePath| file_text(&notes.workspace, file).map(|read| read.text);
        // A block whose file cannot be read now has nothing to tell.
        let told = |block| ToldBlock::of(block, || text_of(&block.file).unwrap_or_default());
        let above = notes_told(list.above(self.number).map(told));
        Ok(GiveTaskRequest {
            place: None,
            instruction: text_of(&self.file)?,
            asked: self.asked,
            about: About::TheNotesAbove(above),
        })
    }

    fn at_work(&self, task: &Task) -> Role {
        let asking = Asking {
            state: AskingState::AtWork {
                since: task.given_at,
            },
            place: self.asking.place.clone(),
        };
        let kind = match self.asked {
            Asked::AnAnswer => RoleKind::Question(asking),
            Asked::AChange => RoleKind::Task(asking),
        };
        let depth = self.depth;
        Role { kind, depth }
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
        role: given.at_work(task),
    };
    set_role(&notes.documents, &request)?;
    Ok(say_its_block(&notes.tasks, task.number, given.number)?)
}
