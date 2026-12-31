//! The `write_ends` command of the notes feature: writes into the notes what has become of the lines that were given.

use crate::kernel::note_line::NoteState;
use crate::notes::internals::domain::marked_line::{answer_below, failure_below};
use crate::notes::internals::domain::notes_now::NotesNow;
use crate::notes::internals::domain::places::notes_file;
use crate::notes::main::Notes;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Noted, State, Task};
use crate::workspace::commands::edit_text::{EditTextRequest, edit_text};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, FilePath, Refusal, TextEdit};

/// How often a mark is written while the person changes it.
const TRIES: usize = 3;

/// The `write_ends` command: for each task that stands in the notes and is over, the mark of its line and what its agent
/// said last below that. It is called after each piece of news of the tasks, and writes each end once.
///
/// `- [?~3] which clock?` becomes `- [?x3] which clock?` with the answer below it, each line after two blanks. The answer
/// is written as the agent, so that it is marked and can be taken back as its code can. A task that failed has the reason
/// there, and one that the person stopped is open again.
///
/// The line is found by its number, so it may have been changed or moved meanwhile. Where it is gone nothing is written:
/// the answer is with the task then. What the person types at the same time is kept, wherever it is.
pub fn write_ends(notes: &Notes) {
    let Ok(file) = notes_file() else {
        return;
    };
    let tasks = tasks_now(&notes.tasks);
    let over = tasks
        .iter()
        .filter(|task| task.noted == Noted::Yes && task.state.is_over());
    let written = over.filter(|task| write_the_end(notes, &file, task));
    if written.count() > 0 {
        save_the_notes(notes);
    }
}

/// Whether there was a line to write it to. The mark goes first: whoever writes that writes the rest too, so two threads
/// never write one answer twice.
fn write_the_end(notes: &Notes, file: &FilePath, task: &Task) -> bool {
    let end = End::of(task);
    for _ in 0..TRIES {
        let Some(edits) = edits_of(notes, file, task, &end) else {
            return false;
        };
        match edit(notes, edits.mark, Author::Person) {
            Ok(()) => {
                // It goes at a point, which no typing takes away. A failure leaves the answer with the task.
                drop(edit(notes, edits.below, end.author));
                return true;
            }
            Err(Refusal::TextChanged { .. }) => {}
            Err(_) => return false,
        }
    }
    false
}

/// What is written for a task that is over.
struct End {
    state: NoteState,
    below: String,
    /// Who wrote what is below the line.
    author: Author,
}

impl End {
    fn of(task: &Task) -> End {
        let number = task.number.0;
        let agent = task.session.map_or(Author::Person, Author::Session);
        let (state, below, author) = match &task.state {
            State::Done => (NoteState::Done(number), answer_below(&task.words), agent),
            State::Failed(why) => {
                let below = failure_below(&why.text());
                (NoteState::Failed(number), below, Author::Person)
            }
            _ => (NoteState::Open, String::new(), Author::Person),
        };
        End {
            state,
            below,
            author,
        }
    }
}

struct Edits {
    mark: TextEdit,
    below: TextEdit,
}

/// `None` when no line has the task as given.
fn edits_of(notes: &Notes, file: &FilePath, task: &Task, end: &End) -> Option<Edits> {
    let read = file_text(&notes.workspace, file).ok()?;
    let file = file.clone();
    let now = NotesNow { file, read };
    let given = NoteState::Given(task.number.0);
    let line = now
        .lines()
        .into_iter()
        .find(|line| line.mark.state == given)?;
    Some(Edits {
        mark: now.with_the_state(&line, end.state),
        below: now.below(&line, end.below.clone()),
    })
}

fn edit(notes: &Notes, edit: TextEdit, author: Author) -> Result<(), Refusal> {
    if edit.range.is_empty() && edit.text.is_empty() {
        return Ok(());
    }
    let edits = vec![edit];
    edit_text(&notes.workspace, &EditTextRequest { edits, author }).map(|_| ())
}

/// Notes that cannot be saved stay unsaved, and the person is told of that as for any other file.
pub(super) fn save_the_notes(notes: &Notes) {
    if let Ok(file) = notes_file() {
        let request = SaveFileRequest {
            file: Some(file),
            author: Author::Person,
        };
        drop(save_file(&notes.workspace, &request));
    }
}
