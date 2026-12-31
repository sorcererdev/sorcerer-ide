//! The `give_line` command of the notes feature: a person gives one marked line of their notes to an agent.

use crate::documents::queries::place_in_block::{PlaceInBlockRequest, place_in_block};
use crate::kernel::note_line::{NoteKind, NoteState};
use crate::notes::commands::write_ends::write_ends;
use crate::notes::internals::domain::marked_line::MarkedLine;
use crate::notes::internals::domain::notes_now::NotesNow;
use crate::notes::internals::domain::places::notes_file;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::tasks::commands::give_task::{About, GiveTaskRequest, give_task};
use crate::tasks::commands::stop_task::stop_task;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Asked, Task, TaskNumber, TasksRefusal};
use crate::workspace::commands::edit_text::{EditTextRequest, edit_text};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, FilePath, Refusal};

/// How often the line is looked for while the notes change.
const TRIES: usize = 3;

/// What the caller asks `give_line` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiveLineRequest {
    /// The bytes of the line, in a block of the notes. They are not empty: a place with nothing selected stands for all of
    /// the section around it. Of several lines the first is given.
    pub place: PlaceInBlockRequest,
}

/// The `give_line` command: starts one agent on a line of the notes, and gives the task.
///
/// 1. Write what has become of the tasks that are over, so that a line that was just answered is not given again.
/// 2. Find the line, and refuse one that is a note, is at work or is done.
/// 3. Give its task: the text of the line and of those that belong to it, with the notes above it to read. A question
///    gets the tools that change nothing.
/// 4. Write the number of the task into the mark, as the person, and save the notes.
///
/// `- [?] which clock?` becomes `- [?~3] which clock?` when it is given as task 3. When the mark cannot be written, as the
/// line went meanwhile, the task is stopped and the refusal is told. Nothing waits for the agent: `write_ends` writes its
/// answer once it is there.
pub fn give_line(notes: &Notes, request: &GiveLineRequest) -> Result<Task, NotesRefusal> {
    write_ends(notes);
    let found = Found::by(notes, &request.place)?;
    refuse_one_that_is_not_open(notes, &found)?;
    let task = give_task(&notes.tasks, &found.its_task(request))?;
    if let Err(refusal) = write_the_number(notes, &found, task.number) {
        stop_task(&notes.tasks, task.number)?;
        return Err(refusal.into());
    }
    // The task may be over before its number was there to be found.
    write_ends(notes);
    save_the_notes(notes, found.notes.file);
    Ok(task)
}

/// A marked line, and the notes that it is in.
struct Found {
    notes: NotesNow,
    line: MarkedLine,
}

impl Found {
    /// The place and the text are asked for one after the other, so they count only when the text stayed the same.
    fn by(notes: &Notes, asked: &PlaceInBlockRequest) -> Result<Found, NotesRefusal> {
        let file = notes_file()?;
        for _ in 0..TRIES {
            let read = file_text(&notes.workspace, &file)?;
            let place = place_in_block(&notes.documents, asked).map_err(TasksRefusal::from)?;
            if place.file != file {
                return Err(NotesRefusal::NotTheNotes);
            }
            if file_text(&notes.workspace, &file)?.version == read.version {
                return Found::on_line(NotesNow { file, read }, place.lines.0);
            }
        }
        Err(Refusal::TextChanged { file }.into())
    }

    fn on_line(notes: NotesNow, number: usize) -> Result<Found, NotesRefusal> {
        let mut lines = notes.lines().into_iter();
        let line = lines.find(|line| line.number == number);
        let line = line.ok_or(NotesRefusal::PlainLine)?;
        Ok(Found { notes, line })
    }

    fn its_task(&self, request: &GiveLineRequest) -> GiveTaskRequest {
        GiveTaskRequest {
            place: request.place.clone(),
            instruction: self.line.text.clone(),
            asked: match self.line.mark.kind {
                NoteKind::Question => Asked::AnAnswer,
                NoteKind::Task => Asked::AChange,
            },
            about: About::TheNotesAbove(self.notes.above(&self.line).to_string()),
        }
    }
}

/// A line that failed may be given again, and one that an earlier run of the core gave: no program outlives its core.
fn refuse_one_that_is_not_open(notes: &Notes, found: &Found) -> Result<(), NotesRefusal> {
    match found.line.mark.state {
        NoteState::Open | NoteState::Failed(_) => Ok(()),
        NoteState::Done(_) => Err(NotesRefusal::DoneAlready),
        NoteState::Given(task) if is_at_work(notes, &found.notes.file, task) => {
            Err(NotesRefusal::AtWork { task })
        }
        NoteState::Given(_) => Ok(()),
    }
}

fn is_at_work(notes: &Notes, file: &FilePath, task: u64) -> bool {
    let tasks = tasks_now(&notes.tasks);
    let found = tasks
        .iter()
        .find(|other| other.number.0 == task && other.place.file == *file);
    found.is_some_and(|task| !task.state.is_over())
}

/// Writes the number into the mark. Any other line that was given under this number is of an earlier run, and is opened
/// in the same change: the answer would else be written under it.
fn write_the_number(notes: &Notes, found: &Found, task: TaskNumber) -> Result<(), Refusal> {
    let given = NoteState::Given(task.0);
    let edits = found.notes.lines().into_iter().filter_map(|line| {
        if line.number == found.line.number {
            Some(found.notes.with_the_state(&line, given))
        } else if line.mark.state == given {
            Some(found.notes.with_the_state(&line, NoteState::Open))
        } else {
            None
        }
    });
    let request = EditTextRequest {
        edits: edits.collect(),
        author: Author::Person,
    };
    edit_text(&notes.workspace, &request).map(|_| ())
}

/// Notes that cannot be saved stay unsaved, and the person is told of that as for any other file.
fn save_the_notes(notes: &Notes, file: FilePath) {
    let request = SaveFileRequest {
        file: Some(file),
        author: Author::Person,
    };
    drop(save_file(&notes.workspace, &request));
}
