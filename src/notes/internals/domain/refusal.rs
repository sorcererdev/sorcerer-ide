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
    /// The notes show a part of the code that was to go in, in a block that begins with `first_line`.
    APartIsShown { first_line: String },
    /// The block is no question and no task, such as a text, which is for the person alone.
    AsksForNothing,
    /// An agent works on the block.
    AtWork { task: u64 },
    /// The question was answered, or the task is done.
    DoneAlready,
    /// No agent offered code for the block.
    NothingOffered,
}

impl NotesRefusal {
    /// The refusal in plain words, as a person reads it.
    pub fn text(&self) -> String {
        match self {
            NotesRefusal::Workspace(refusal) => refusal.text(),
            NotesRefusal::Documents(refusal) => refusal.text(),
            NotesRefusal::Tasks(refusal) => refusal.text(),
            NotesRefusal::APartIsShown { first_line } => {
                format!("a part of it is in the notes already: `{first_line}`")
            }
            NotesRefusal::AsksForNothing => "this is no question and no task".to_string(),
            NotesRefusal::AtWork { task } => {
                format!("the agent of task {task} is at work on this")
            }
            NotesRefusal::DoneAlready => "this is done: ask below it to go on".to_string(),
            NotesRefusal::NothingOffered => "no code was offered here".to_string(),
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
