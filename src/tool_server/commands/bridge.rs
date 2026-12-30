//! The `bridge` command of the tool server feature: carries an agent's lines to the running core
//! and the replies back.

use crate::agents::Ticket;
use crate::tool_server::main::ToolServer;
use crate::tool_server::queries::claim_line::claim_line;
use crate::tool_server::{BridgeEnd, ToolsLinkError};

/// The `bridge` command: the agent's end of a session. It connects to the running core, and
/// carries this process's input to it and its replies to this process's output until either side
/// ends. The workspace and agents of `tool_server` are not used: they are the running core's.
///
/// An agent that sends three `ping`s and closes its end gets three replies, and the answer is
/// `BridgeEnd::InputEnded`. When the core stops first it is `BridgeEnd::CoreClosed`, and with no
/// core serving the repository, `ToolsLinkError::NoCore`.
///
/// With a `ticket` the core started the agent, and the bridge shows it before anything of the input. No reply comes to
/// that. A ticket that the core does not take ends the connection.
///
/// Such an agent has no other tools, so it is asked to end when it has lost the core, for whatever reason. When the core
/// is killed no agent works on that nobody hears. An agent with no ticket is the person's own, and is never asked. An agent's
/// program that ends in the usual way may interrupt this process and leave its input open: nobody is asked then either.
pub fn bridge(
    tool_server: &ToolServer,
    ticket: Option<&Ticket>,
) -> Result<BridgeEnd, ToolsLinkError> {
    let first_line = ticket.map(claim_line);
    let ended = tool_server.session_link.bridge(first_line.as_deref());
    if ticket.is_some() && ended != Ok(BridgeEnd::InputEnded) {
        tool_server.parent_program.end();
    }
    ended
}
