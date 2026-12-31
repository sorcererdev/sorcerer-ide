//! The `who_is_session` query of the agents feature: who a session is, for one who writes it down for good.

use crate::agents::internals::domain::who_it_is::WhoItIs;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// The `who_is_session` query: the program of `session` and the bytes that were drawn for it. It is known for as long as
/// the core runs, as the last change of a session may be followed only after the session has closed. `None` for a number
/// that no session had.
///
/// Session 1, whose client said `claude-code` `2.1`, has the program `claude-code`. It has so too when the core named it
/// `task 2  make now monotonic`: this is not the name that a person reads (see `name_of_session`).
pub fn who_is_session(agents: &Agents, session: SessionNumber) -> Option<WhoItIs> {
    agents.connected.who_is(session)
}
