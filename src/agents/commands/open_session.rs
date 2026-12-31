//! The `open_session` command of the agents feature: a new session with the tools it may call;
//! gives its number.

use crate::agents::internals::domain::grant::Grant;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// What the caller asks `open_session` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSessionRequest {
    /// The tools the session may call.
    pub may_call: Grant,
}

/// The `open_session` command: a session is connected, as of the time the clock says now, with no
/// client name yet, and its number is given back.
///
/// Numbers start at 1 and go up by one, and a number is never used twice in one run: opening two
/// sessions gives 1 and 2; closing 2 and opening again gives 3. Its 16 random bytes are drawn here too, by which
/// `who_is_session` tells it from every other session there ever was.
pub fn open_session(agents: &Agents, request: &OpenSessionRequest) -> SessionNumber {
    let drawn = agents.random.sixteen();
    agents
        .connected
        .open(agents.clock.now(), request.may_call.clone(), drawn)
}
