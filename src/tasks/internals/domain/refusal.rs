//! Why the tasks feature refused a request.

use crate::agents::NotStarted;
use crate::documents::DocumentsRefusal;

use super::held_tasks::MOST_AT_ONCE;
use super::instruction::LONGEST_INSTRUCTION;
use super::task::TaskNumber;

/// Why a request to the tasks feature was refused. Nothing is changed by a refused request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TasksRefusal {
    /// As many tasks as there may be are at work.
    TooMany,
    /// The instruction has nothing but blanks, or is longer than 4,096 bytes.
    BadInstruction,
    NoSuchTask {
        task: TaskNumber,
    },
    /// The task cannot be forgotten before it is over.
    StillWorking {
        task: TaskNumber,
    },
    /// No program was started, so there is no task.
    NotStarted(NotStarted),
    /// The core is about to end.
    Closing,
    /// The place of the task is not known, for this reason.
    Documents(DocumentsRefusal),
}

impl TasksRefusal {
    /// The refusal in plain words, as a person reads it, such as "the claude program was not found".
    pub fn text(&self) -> String {
        match self {
            TasksRefusal::TooMany => {
                format!("{MOST_AT_ONCE} tasks are at work: stop one or wait")
            }
            TasksRefusal::BadInstruction => {
                format!("a task is 1 to {LONGEST_INSTRUCTION} bytes, and not only blanks")
            }
            TasksRefusal::NoSuchTask { task } => format!("there is no task {task}"),
            TasksRefusal::StillWorking { .. } => "the task is still working".to_string(),
            TasksRefusal::NotStarted(NotStarted::NotFound) => {
                "the claude program was not found".to_string()
            }
            TasksRefusal::NotStarted(NotStarted::NotOnThisSystem) => {
                "tasks can be given on Unix only".to_string()
            }
            TasksRefusal::NotStarted(NotStarted::Failed) => {
                "the claude program could not be started".to_string()
            }
            TasksRefusal::Closing => "the core is about to end".to_string(),
            TasksRefusal::Documents(refusal) => refusal.text(),
        }
    }
}

impl From<DocumentsRefusal> for TasksRefusal {
    fn from(refusal: DocumentsRefusal) -> TasksRefusal {
        TasksRefusal::Documents(refusal)
    }
}

impl From<NotStarted> for TasksRefusal {
    fn from(refusal: NotStarted) -> TasksRefusal {
        TasksRefusal::NotStarted(refusal)
    }
}
