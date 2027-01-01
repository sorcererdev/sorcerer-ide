//! The role of a block: what it is in a document for work with agents, such as a question, and the facts that its header
//! shows.

use std::time::SystemTime;

use crate::agents::ConversationId;

use crate::workspace::FilePath;

/// What a block is, and how deep it is below others. A block of the code buffer has no role.
///
/// None of it is in a text: a key or the core sets it. The question `what draws the stars?`, asked below a note, is a
/// `Question` at depth 1, and its answer is an `Answer` at depth 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    pub kind: RoleKind,
    /// 0 for a block that is below none. What is under a block is the run of blocks after it that are deeper: no block
    /// names the one that it is under.
    ///
    /// It is kept as it was given, also where the block above is taken out. Whoever reads the list takes a block for at most
    /// one deeper than the one above it. So a block that goes and comes back changes no other.
    pub depth: usize,
}

impl Role {
    /// The role as the next core has it. What was at work is open, as no program of an agent outlives the core. All else
    /// stays, also the place where it was asked.
    pub fn after_a_restart(self) -> Role {
        let kind = match self.kind {
            RoleKind::Question(asking) => RoleKind::Question(asking.after_a_restart()),
            RoleKind::Task(asking) => RoleKind::Task(asking.after_a_restart()),
            kind @ (RoleKind::Note | RoleKind::Answer | RoleKind::Code) => kind,
        };
        Role { kind, ..self }
    }
}

/// The kinds of block. Only what was asked of an agent has a state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleKind {
    /// Text of the person.
    Note,
    /// What is to be answered in words.
    Question(Asking),
    /// What is to be done to the code.
    Task(Asking),
    /// What an agent said.
    Answer,
    /// Lines of the repository's code.
    Code,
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
            RoleKind::Answer => true,
            RoleKind::Note | RoleKind::Code => false,
        }
    }

    /// The facts of a question or a task. Nobody is asked by any other kind.
    pub fn asking(&self) -> Option<&Asking> {
        match self {
            RoleKind::Question(asking) | RoleKind::Task(asking) => Some(asking),
            RoleKind::Note | RoleKind::Answer | RoleKind::Code => None,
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
    /// With the conversation of what was asked above it. Which block that is, the order of the list says: no block names
    /// another, so a move or a block that goes leaves none that is wrong.
    FromAbove,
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
