//! The `claim_session` command of the agents feature: a session shows the ticket of a program that the core started.

use crate::agents::internals::domain::connected_sessions::Claimed;
use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// What the caller asks `claim_session` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimSessionRequest {
    pub session: SessionNumber,
    pub ticket: Ticket,
}

/// The `claim_session` command: whether `session` is the one that `ticket` was given out for. It is called by the name of
/// the ticket from then on, whatever its client says, and may call no tool that the ticket is not good for.
///
/// With a ticket for `task 2  make now monotonic`, session 3 that shows it is `Yes`, and session 4 that shows it after that
/// is `No`. So is a ticket that was never given out, one that is no longer expected, and a session that is not connected.
pub fn claim_session(agents: &Agents, request: &ClaimSessionRequest) -> Claimed {
    agents.connected.claim(request.session, &request.ticket)
}
