//! The `may_call` query of the agents feature: whether a session may call a tool.

use crate::agents::internals::domain::grant::Permission;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// What the caller asks `may_call` for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayCallRequest<'a> {
    pub session: SessionNumber,
    pub tool: &'a str,
}

/// The `may_call` query: `Allowed` when the session is connected and was given the tool, and
/// `Refused` otherwise, a session that is not connected included.
///
/// A session opened with `nodes` may call `nodes` but not `replace_node`; once closed, it may
/// call neither.
pub fn may_call(agents: &Agents, request: &MayCallRequest<'_>) -> Permission {
    agents
        .connected
        .permission_for(request.session, request.tool)
}
