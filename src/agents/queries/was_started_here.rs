//! The `was_started_here` query of the agents feature: whether the core started the program of a session.

use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// The `was_started_here` query: whether `session` showed the ticket of a program that the core started, as a person gave a
/// task or asked a question in the editor. It stays so once the session is closed. An agent that a person started in a
/// terminal has no ticket, and is none.
pub fn was_started_here(agents: &Agents, session: SessionNumber) -> bool {
    agents.connected.was_started_here(session)
}
