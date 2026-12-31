//! The `give_at_code` command of the notes feature: gives a task at the code, and has it stand in the notes.

use crate::kernel::note_line::{NoteKind, NoteMark, NoteState, place_in_the_code};
use crate::notes::commands::write_ends::{save_the_notes, write_ends};
use crate::notes::internals::domain::marked_line::line_given_at_the_code;
use crate::notes::internals::domain::notes_now::NotesNow;
use crate::notes::internals::domain::places::notes_file;
use crate::notes::main::Notes;
use crate::tasks::commands::give_task::{GiveTaskRequest, give_task};
use crate::tasks::commands::say_it_is_noted::say_it_is_noted;
use crate::tasks::{Asked, Noted, Task, TasksRefusal};
use crate::workspace::commands::edit_text::{EditTextRequest, edit_text};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, Refusal};

/// The `give_at_code` command: gives a task where the person is in the code, and writes it as the last line of the notes.
///
/// `make now monotonic`, given in `now` as task 3, is `- [~3] make now monotonic  @ src/clock.rs:35` there, and a question
/// has the mark `- [?~3]`. So its end is written below that line, as for one that was given in the notes.
/// Given where the buffer shows no code it is `- [~3] show me the clock`, as a line that the person wrote there is.
///
/// Where there is no file of the notes none is made, and the task has no line. It has none either where that could not be
/// written, as when the file was changed on the disk: the agent works all the same. A refusal is always of the task itself.
pub fn give_at_code(notes: &Notes, request: &GiveTaskRequest) -> Result<Task, TasksRefusal> {
    let task = give_task(&notes.tasks, request)?;
    let is_written = write_its_line(notes, &task).is_ok();
    if !is_written || say_it_is_noted(&notes.tasks, task.number).is_err() {
        return Ok(task);
    }
    // The task may be over before its line was there to be found.
    write_ends(notes);
    save_the_notes(notes);
    let noted = Noted::Yes;
    Ok(Task { noted, ..task })
}

/// Any line that was given under this number before is of an earlier run, and is opened in the same change.
fn write_its_line(notes: &Notes, task: &Task) -> Result<(), Refusal> {
    let file = notes_file()?;
    let read = file_text(&notes.workspace, &file)?;
    let now = NotesNow { file, read };
    let mut edits = now.older_ones_opened(task.number.0, None);
    edits.push(now.at_the_end(&its_line(task)));
    let author = Author::Person;
    edit_text(&notes.workspace, &EditTextRequest { edits, author }).map(|_| ())
}

fn its_line(task: &Task) -> String {
    let mark = NoteMark {
        kind: match task.asked {
            Asked::AnAnswer => NoteKind::Question,
            Asked::AChange => NoteKind::Task,
        },
        state: NoteState::Given(task.number.0),
    };
    let place = task.place.as_ref();
    let place = place.map(|place| place_in_the_code(place.file.as_str(), place.lines.0));
    line_given_at_the_code(mark, &task.instruction, place.as_deref())
}
