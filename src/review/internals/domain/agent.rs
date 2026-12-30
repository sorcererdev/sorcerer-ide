//! An agent as the review names it.

use std::time::SystemTime;

use crate::workspace::SessionNumber;

/// An agent that changed something: a session of one run of the core. The numbers of the sessions begin again with
/// each run, so session 1 of run 2 is another agent than session 1 of run 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgentSeen {
    pub run: u64,
    pub session: SessionNumber,
}

/// What the review knows of an agent, also once its session is closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentNow {
    pub agent: AgentSeen,
    /// What its client said it is, in one line, such as `claude-code 2.1.337`. `None` when it had said nothing by its
    /// first change.
    pub client: Option<String>,
    /// When its first change was followed.
    pub first_change: SystemTime,
}
