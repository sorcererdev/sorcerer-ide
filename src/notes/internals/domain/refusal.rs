//! Why the notes feature refused a request.

use crate::documents::DocumentsRefusal;
use crate::tasks::TasksRefusal;
use crate::workspace::Refusal;

/// Why a request to the notes feature was refused. No text of the notes is changed by a refused request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotesRefusal {
    /// The files of the notes could not be made, read or written, for this reason.
    Workspace(Refusal),
    /// The document of the notes could not be changed, for this reason.
    Documents(DocumentsRefusal),
    /// No task was given, for this reason.
    Tasks(TasksRefusal),
    /// The line is not in the notes.
    NotTheNotes,
    /// The line has no mark: it is for the person alone.
    PlainLine,
    /// An agent works on the line.
    AtWork { task: u64 },
    /// The line was answered, or its task is done.
    DoneAlready,
}

impl NotesRefusal {
    /// The refusal in plain words, as a person reads it.
    pub fn text(&self) -> String {
        match self {
            NotesRefusal::Workspace(refusal) => refusal.text(),
            NotesRefusal::Documents(refusal) => refusal.text(),
            NotesRefusal::Tasks(refusal) => refusal.text(),
            NotesRefusal::NotTheNotes => "only a line of the notes can be given".to_string(),
            NotesRefusal::PlainLine => "this is no question and no task".to_string(),
            NotesRefusal::AtWork { task } => {
                format!("the agent of task {task} is at work on this")
            }
            NotesRefusal::DoneAlready => "this is done: ask below it to go on".to_string(),
        }
    }
}

impl From<Refusal> for NotesRefusal {
    fn from(refusal: Refusal) -> NotesRefusal {
        NotesRefusal::Workspace(refusal)
    }
}

impl From<TasksRefusal> for NotesRefusal {
    fn from(refusal: TasksRefusal) -> NotesRefusal {
        NotesRefusal::Tasks(refusal)
    }
}

impl From<DocumentsRefusal> for NotesRefusal {
    fn from(refusal: DocumentsRefusal) -> NotesRefusal {
        NotesRefusal::Documents(refusal)
    }
}
