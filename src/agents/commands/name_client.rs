//! The `name_client` command of the agents feature: records what the client says it is.

use crate::agents::internals::domain::client::Client;
use crate::agents::main::Agents;
use crate::workspace::SessionNumber;

/// What the caller asks `name_client` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameClientRequest {
    pub session: SessionNumber,
    pub client: Client,
}

/// The `name_client` command: the session now has this client, in place of any before. A session
/// that is not connected is left alone, and nothing is said. So is one that has shown a ticket: it is called as the core
/// named it.
///
/// Naming session 1 `claude-code` `2.1.337` makes `sessions` give that client for number 1.
pub fn name_client(agents: &Agents, request: &NameClientRequest) {
    agents
        .connected
        .name(request.session, request.client.clone());
}
