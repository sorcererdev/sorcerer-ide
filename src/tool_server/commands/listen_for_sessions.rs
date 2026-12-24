//! The `listen_for_sessions` command of the tool server feature: makes the core reachable for
//! agents, before it serves them.

use crate::tool_server::ToolsLinkError;
use crate::tool_server::main::{SessionListening, ToolServer};

/// The `listen_for_sessions` command: starts to listen for agents. From then on one that connects
/// finds the core, and waits until the `serve_tools` command, given the [`SessionListening`],
/// answers.
///
/// So the program says "serving" between the two, and it is true. With another core serving the
/// same repository it gives `ToolsLinkError::AlreadyServing`.
pub fn listen_for_sessions(tool_server: &ToolServer) -> Result<SessionListening, ToolsLinkError> {
    tool_server.session_link.listen().map(SessionListening)
}
