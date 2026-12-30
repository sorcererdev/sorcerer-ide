//! A task that a person gave to an agent, and what has become of it.

use std::fmt;
use std::time::SystemTime;

use crate::agents::{ConversationId, WhyFailed};
use crate::documents::PlaceInFile;
use crate::workspace::SessionNumber;

/// The number of a task: 1 for the first that this core was given, and never used twice in one run. One whose program did
/// not start had a number too, so they may have gaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskNumber(pub u64);

impl fmt::Display for TaskNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// One task as it is now: what a person asked for, where, and the agent that works on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub number: TaskNumber,
    /// The first line of the instruction, 64 characters of it at most.
    pub title: String,
    /// Where it was given, as the file was then.
    pub place: PlaceInFile,
    pub instruction: String,
    pub given_at: SystemTime,
    pub state: State,
    /// The last that the agent said, 8 KiB of it at most. A question to the person is here.
    pub words: String,
    /// The agent's session, once it is known.
    pub session: Option<SessionNumber>,
    /// By this a later version could go on with the conversation. It is told to nobody.
    pub conversation: Option<ConversationId>,
}

impl Task {
    /// What the session of task `number` is called, such as `task 2  make now monotonic`.
    pub fn name_of(number: TaskNumber, title: &str) -> String {
        format!("task {number}  {title}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The program was started, and nothing was heard of it yet.
    Starting,
    /// `tool` is the one that it last called, such as `replace_node`.
    Working {
        tool: Option<String>,
    },
    /// It was told to stop, and is not gone yet.
    Stopping,
    /// The agent worked to its end. Its words say what it did, or what it needs to know.
    Done,
    /// It was stopped.
    Stopped,
    Failed(Why),
}

impl State {
    /// Whether the program is gone.
    pub fn is_over(&self) -> bool {
        matches!(self, State::Done | State::Stopped | State::Failed(_))
    }
}

/// Why a task failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    TheProgram(WhyFailed),
    /// The agent never had the core's tools, as no session has shown the ticket. Or it ended with no answer, and its
    /// session was closed: it had lost them, or its program ended by itself and closed the session on the way.
    NoTools,
    /// It called a tool that is not one of the core's, and was stopped for that.
    OtherTool(String),
}
