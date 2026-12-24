//! The `send` command of the protocol feature: sends one request to the running core.

use crate::protocol::main::Protocol;
use crate::protocol::messages::{LinkError, Reply, Request};

/// The `send` command: sends `request` to the core that is serving and gives back its reply.
/// With no core serving it gives `LinkError::NoCore`.
pub fn send(protocol: &Protocol, request: &Request) -> Result<Reply, LinkError> {
    protocol.link.send(request)
}
