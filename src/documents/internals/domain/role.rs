//! The role of a block: what it is in a document for work with agents, such as a question, and the facts that its header
//! shows.

use std::time::SystemTime;

use crate::agents::ConversationId;

use crate::workspace::FilePath;

use super::block::BlockNumber;
use super::offers::Offered;

/// What a block is, and which block it belongs to. A block of the code buffer has no role.
///
/// None of it is in a text: a key or the core sets it. The question `what draws the stars?`, asked in block 2, is a
/// `Question`, and what the agent said is an `Answer` of block 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    pub kind: RoleKind,
}

impl Role {
    /// The role as the next core has it. What was at work is open, as no program of an agent outlives the core. All else
    /// stays, also the place where it was asked.
    pub fn after_a_restart(self) -> Role {
        let kind = match self.kind {
            RoleKind::Question(asking) => RoleKind::Question(asking.after_a_restart()),
            RoleKind::Task(asking) => RoleKind::Task(asking.after_a_restart()),
            kind @ (RoleKind::Text | RoleKind::Answer { .. } | RoleKind::Code { .. }) => kind,
        };
        Role { kind }
    }

    /// The role with each block that it names under the number that `now` gives for it. One that has none is named no more.
    pub fn naming(self, now: impl Fn(BlockNumber) -> Option<BlockNumber>) -> Role {
        let asking_now = |asking: Asking| Asking {
            begins: match asking.begins {
                Begins::Anew => Begins::Anew,
                Begins::From(number) => now(number).map_or(Begins::Anew, Begins::From),
            },
            ..asking
        };
        let kind = match self.kind {
            RoleKind::Text => RoleKind::Text,
            RoleKind::Question(asking) => RoleKind::Question(asking_now(asking)),
            RoleKind::Task(asking) => RoleKind::Task(asking_now(asking)),
            RoleKind::Answer { of } => RoleKind::Answer {
                of: of.and_then(now),
            },
            RoleKind::Code { of } => RoleKind::Code {
                of: of.and_then(now),
            },
        };
        Role { kind }
    }
}

/// The kinds of block. Only what was asked of an agent has a state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleKind {
    /// Text of the person.
    Text,
    /// What is to be answered in words.
    Question(Asking),
    /// What is to be done to the code.
    Task(Asking),
    /// What an agent said, to the question or the task `of`. That is `None` where it is long gone.
    Answer { of: Option<BlockNumber> },
    /// Lines of the repository's code. With `of` they are what the agent of that task changed. `None` is code that a person
    /// put there.
    Code { of: Option<BlockNumber> },
}

impl RoleKind {
    /// Whether nobody types in a block of this kind, as its text is what was said between a person and an agent: a question
    /// or a task from when it is sent until it fails, and an answer always. One whose agent was stopped is open again.
    ///
    /// `which clock?` can be changed until the person sends it. With an agent at work on it, and with the answer below it, a
    /// change would reach nobody.
    pub fn is_kept_as_it_is(&self) -> bool {
        match self {
            RoleKind::Question(asking) | RoleKind::Task(asking) => match asking.state {
                AskingState::AtWork { .. } | AskingState::Done { .. } => true,
                AskingState::Open | AskingState::Failed { .. } => false,
            },
            RoleKind::Answer { .. } => true,
            RoleKind::Text | RoleKind::Code { .. } => false,
        }
    }

    /// The facts of a question or a task. Nobody is asked by any other kind.
    pub fn asking(&self) -> Option<&Asking> {
        match self {
            RoleKind::Question(asking) | RoleKind::Task(asking) => Some(asking),
            RoleKind::Text | RoleKind::Answer { .. } | RoleKind::Code { .. } => None,
        }
    }

    /// The question or the task that an answer, or code that an agent changed, belongs to.
    pub fn of(&self) -> Option<BlockNumber> {
        match self {
            RoleKind::Answer { of } | RoleKind::Code { of } => *of,
            RoleKind::Text | RoleKind::Question(_) | RoleKind::Task(_) => None,
        }
    }
}

/// The facts of a question or a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub state: AskingState,
    /// `None` where it was asked at no code.
    pub place: Option<PlaceAsked>,
    pub begins: Begins,
    /// How many definitions and files its agent had changed when it ended. It is said once: what a person keeps or takes back
    /// since changes nothing here. 0 for a question, and until an agent ends.
    pub changed: usize,
    /// How much its agent was told when it was last given. It stays once the agent has ended. `None` until it is given.
    pub sent: Option<Sent>,
    /// The code that its agent offered to show, each place once and 20 at most. It is there once the agent has ended, also
    /// where that failed, and shown in no buffer until the person asks.
    pub offered: Vec<Offered>,
}

/// How much an agent was told, and when. With the time of the end it says how long an answer took. It is numbers alone and no
/// text, and no header shows it: it is there to judge by how much an agent should be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// All that its program was given.
    pub bytes: usize,
    pub at: SystemTime,
}

/// What the agent of a question or a task begins with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Begins {
    /// With nothing that was said before.
    #[default]
    Anew,
    /// With the conversation of this question or task. A move changes nothing of it. Where that one is not done, it is what
    /// that one goes on from. Nobody is shown it, and no agent is told of it.
    From(BlockNumber),
}

impl Asking {
    fn after_a_restart(self) -> Asking {
        let state = match self.state {
            AskingState::AtWork { .. } => AskingState::Open,
            state => state,
        };
        Asking { state, ..self }
    }
}

/// How far a question or a task is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskingState {
    /// No agent has it: it was not sent yet, or its agent was stopped.
    Open,
    AtWork {
        since: SystemTime,
    },
    Done {
        /// `None` where nobody knows it any more, as in notes from before there were blocks.
        at: Option<SystemTime>,
        /// By this a later question can go on from it. `None` where no agent of this core or an earlier one had it.
        conversation: Option<ConversationId>,
    },
    Failed {
        /// As for one that is done.
        at: Option<SystemTime>,
        /// For the person to read, such as "claude ended with no answer".
        why: String,
    },
}

/// Where in the code something was asked, as the file was then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceAsked {
    pub file: FilePath,
    /// The first and the last line, counted from 1.
    pub lines: (usize, usize),
}
