//! The `expect_no_more` command of the agents feature: a ticket is good for nothing any more.

use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::Agents;

/// The `expect_no_more` command: no session may show `ticket` from now on, as the program that it was given to is gone or
/// was not started. A session that has shown it stays connected and keeps its name. A ticket that is not given out is
/// left alone.
pub fn expect_no_more(agents: &Agents, ticket: &Ticket) {
    agents.connected.expect_no_more(ticket);
}
