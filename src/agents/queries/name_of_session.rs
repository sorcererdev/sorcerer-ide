//! The `name_of_session` query of the agents feature: what a session is called, also once it is closed.

use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// The `name_of_session` query: the name and the version that the client of `session` said, in one line. It is known for
/// as long as the core runs, as the last change of a session may be followed only after the session has closed.
///
/// Session 1, named `claude-code` `2.1` and closed since, gives `claude-code 2.1`. One that never said a name gives
/// `None`.
pub fn name_of_session(agents: &Agents, session: SessionNumber) -> Option<String> {
    agents.connected.client_of(session)?.in_one_line()
}
