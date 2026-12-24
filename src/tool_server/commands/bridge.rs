//! The `bridge` command of the tool server feature: carries an agent's lines to the running core
//! and the replies back.

use crate::tool_server::main::ToolServer;
use crate::tool_server::{BridgeEnd, ToolsLinkError};

/// The `bridge` command: the agent's end of a session. It connects to the running core, and
/// carries this process's input to it and its replies to this process's output until either side
/// ends. The workspace and agents of `tool_server` are not used: they are the running core's.
///
/// An agent that sends three `ping`s and closes its end gets three replies, and the answer is
/// `BridgeEnd::InputEnded`. When the core stops first it is `BridgeEnd::CoreClosed`, and with no
/// core serving the repository, `ToolsLinkError::NoCore`.
pub fn bridge(tool_server: &ToolServer) -> Result<BridgeEnd, ToolsLinkError> {
    tool_server.session_link.bridge()
}
