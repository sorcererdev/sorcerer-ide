//! The `session_of_ticket` query of the agents feature: which session showed a ticket.

use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// The `session_of_ticket` query: the session that showed `ticket`, also once it is closed. It is `None` before one did,
/// and again after `expect_no_more`.
pub fn session_of_ticket(agents: &Agents, ticket: &Ticket) -> Option<SessionNumber> {
    agents.connected.session_of(ticket)
}
