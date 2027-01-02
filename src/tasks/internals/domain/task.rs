//! A task that a person gave to an agent, and what has become of it.

use std::fmt;
use std::time::SystemTime;

use crate::agents::{ConversationId, WhyFailed};
use crate::documents::{BlockNumber, PlaceInFile};
use crate::workspace::SessionNumber;

use super::asked::Asked;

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
    /// A change, or an answer alone.
    pub asked: Asked,
    /// Where it was given, as the file was then. `None` where the person's buffer showed no code.
    pub place: Option<PlaceInFile>,
    pub instruction: String,
    pub given_at: SystemTime,
    /// When its program was gone. `None` until then.
    pub ended_at: Option<SystemTime>,
    /// How many bytes its program was given: how to work, what the person has in the editor, and the instruction.
    pub told_bytes: usize,
    pub state: State,
    pub doing: Doing,
    /// The last that the agent said, 8 KiB of it at most. A question to the person is here.
    pub words: String,
    /// The agent's session, once it is known.
    pub session: Option<SessionNumber>,
    /// The block of the person's notes that asks for it, so that what becomes of it is written there.
    pub noted: Noted,
    /// Once its end had to wait for it, whether its changes were followed by now.
    pub changes: Changes,
    /// By this a later task can go on from the conversation. No window and no agent is told of it.
    pub conversation: Option<ConversationId>,
}

/// Whether all that happened to the files before the end of a task was followed, so that it can be said what its agent
/// changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Changes {
    #[default]
    NotKnownYet,
    AllFollowed,
}

/// Whether a task stands in the person's notes, and in which block. That the block says that an agent is at work does not say
/// so: an earlier run of the core may have left it, whose tasks had the same numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Noted {
    #[default]
    No,
    /// This block of the notes asks for it, and what becomes of it is still to be written there.
    In(BlockNumber),
    /// The same once that was written. It is written once.
    Written(BlockNumber),
}

impl Noted {
    /// The block of the notes that asks for the task.
    pub fn block(self) -> Option<BlockNumber> {
        match self {
            Noted::In(block) | Noted::Written(block) => Some(block),
            Noted::No => None,
        }
    }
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

/// What the agent of a task does now, or did last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    /// It thinks. So it is from the start.
    Thinks,
    /// It calls `tool`. `about` is the file, the name or the text that the call names, once the whole call is there. It is
    /// shown to the person, and goes in no log and no store.
    Calls { tool: String, about: Option<String> },
    /// It writes, and the words of the task are what is there so far.
    Says,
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

impl Why {
    /// The reason for the person to read, such as "claude ended with no answer". The program's own text for it is never
    /// passed on, as it may name an account or a folder.
    pub fn text(&self) -> String {
        let text = match self {
            Why::TheProgram(WhyFailed::NotLoggedIn) => "not logged in: run claude in a terminal",
            Why::TheProgram(WhyFailed::LimitReached) => "the usage limit of the account is reached",
            Why::TheProgram(WhyFailed::ServiceFailed) => "the service behind claude failed",
            Why::TheProgram(WhyFailed::NoAnswer) => "claude ended with no answer",
            Why::TheProgram(WhyFailed::NotTakenUp) => {
                "claude did not take the conversation up again"
            }
            Why::NoTools => "the agent lost, or never had, the tools of the core",
            Why::OtherTool(tool) => {
                return format!("the agent called {tool}, which is not a tool of the core");
            }
        };
        text.to_string()
    }
}
