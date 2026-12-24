//! The `sessions` query of the agents feature: the sessions connected now, in order of number.

use crate::agents::internals::domain::session::SessionNow;
use crate::agents::main::Agents;

/// The `sessions` query: each connected session with its number, its client if it has named
/// one, and how long it has been connected by the clock. A clock that has gone back gives zero.
///
/// With session 1 connected 185 seconds ago and named `claude-code` `2.1.337`, and session 2
/// connected 20 seconds ago and not named, the answer is those two, in that order.
pub fn sessions(agents: &Agents) -> Vec<SessionNow> {
    agents.connected.at(agents.clock.now())
}
