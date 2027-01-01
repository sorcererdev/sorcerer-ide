//! What the core hears of a program of an agent while it runs, and how it is stopped.

/// What is told of one program, in order. The last thing told is `Ended`, always and once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramSaid {
    /// The agent said this.
    Words(String),
    /// The agent called a tool.
    Called(ToolCalled),
    /// The program is gone.
    Ended(ProgramEnd),
}

/// Who is told of what a program says. It is called on a thread of the program's own.
pub type Heard = Box<dyn Fn(ProgramSaid) + Send>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolCalled {
    /// One of the core's tools, such as `replace_node`.
    OfTheCore(String),
    /// Any other, by the program's own name for it. It should have none.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramEnd {
    /// It worked to its end, and these are the agent's last words.
    Answered(String),
    Failed(WhyFailed),
}

/// Why a program failed, by its kind. What the program itself printed of it may name an account, so it goes no further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyFailed {
    /// The person is not logged in with the program.
    NotLoggedIn,
    /// The person's account has no more use of the model for now.
    LimitReached,
    /// Any other fault of the service that the program talks to.
    ServiceFailed,
    /// It ended and gave no answer.
    NoAnswer,
    /// It was to go on from a conversation, and ended before it had begun to: most of the time that one is gone, as the
    /// program keeps none for ever. A program that begins anew never fails so.
    NotTakenUp,
}

/// How a program is stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopHow {
    /// As a person stops it: it may end its turn. It is told to end 2 seconds later, and killed 2 seconds after that.
    EndTheTurn,
    /// As the core does when it ends itself: it is told to end now, and killed 2 seconds later.
    AtOnce,
}
