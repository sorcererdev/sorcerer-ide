//! The `expect_session` command of the agents feature: gives out a ticket for the session of a program that is about to
//! be started.

use crate::agents::internals::domain::client::Client;
use crate::agents::internals::domain::expected_sessions::SessionIs;
use crate::agents::internals::domain::grant::Grant;
use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::Agents;

/// The `expect_session` command: the ticket for one session, which is called `name` once it has shown it.
///
/// The core gives the ticket to the program that it starts, as `sorcerer-ide tools --task 9f0c4e…`, and knows by it which
/// of the sessions is the program's. It is good until a session has shown it with `claim_session`, or until
/// `expect_no_more`.
pub fn expect_session(agents: &Agents, name: &str) -> Ticket {
    expect(agents, name, None)
}

/// `expect_session` for a program that is to have a part of the tools only. Once its session has shown the ticket the core
/// refuses it every tool that is not in `at_most`, whatever the program itself allows.
///
/// With `Grant::of(["nodes", "read_node"])` its call of `replace_node` is refused.
pub fn expect_session_with_at_most(agents: &Agents, name: &str, at_most: Grant) -> Ticket {
    expect(agents, name, Some(at_most))
}

fn expect(agents: &Agents, name: &str, at_most: Option<Grant>) -> Ticket {
    let ticket = Ticket::of(agents.random.sixteen());
    let name = Client::named_by_the_core(name);
    let is = SessionIs { name, at_most };
    agents.connected.expect(ticket.clone(), is);
    ticket
}
