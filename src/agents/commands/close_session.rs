//! The `close_session` command of the agents feature: the session is gone.

use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// What the caller asks `close_session` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseSessionRequest {
    pub session: SessionNumber,
}

/// The `close_session` command: the session is no longer connected and may call nothing. A
/// session that is not connected is left alone, and nothing is said.
///
/// With sessions 1 and 2 connected, closing 1 leaves only 2, and the next session is 3.
pub fn close_session(agents: &Agents, request: &CloseSessionRequest) {
    agents.connected.close(request.session);
}
