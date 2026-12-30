//! The `expect_session` command of the agents feature: gives out a ticket for the session of a program that is about to
//! be started.

use crate::agents::internals::domain::client::Client;
use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::Agents;

/// The `expect_session` command: the ticket for one session, which is called `name` once it has shown it.
///
/// The core gives the ticket to the program that it starts, as `sorcerer-ide tools --task 9f0c4e…`, and knows by it which
/// of the sessions is the program's. It is good until a session has shown it with `claim_session`, or until
/// `expect_no_more`.
pub fn expect_session(agents: &Agents, name: &str) -> Ticket {
    let ticket = Ticket::of(agents.random.sixteen());
    let name = Client::named_by_the_core(name);
    agents.connected.expect(ticket.clone(), name);
    ticket
}
