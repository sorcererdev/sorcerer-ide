//! The link to the core as the view uses it: one connection that watches a document.

use std::time::Instant;

use sorcerer_ide::protocol::messages::{LinkError, Reply, Request};

/// A connection to the core that watches one document. Making it sends `Watch` for that
/// document, so the core's reply to it, the document, is the first [`CoreLink::next`].
///
/// The socket ([`SocketCoreLink`]) and an in-process core ([`InProcessCoreLink`]) both give one.
///
/// [`SocketCoreLink`]: crate::link::socket_core_link::SocketCoreLink
/// [`InProcessCoreLink`]: crate::link::in_process_core_link::InProcessCoreLink
pub trait CoreLink: Send + Sync {
    /// Sends `request` to the core, without waiting for its reply.
    fn ask(&self, request: &Request) -> Result<(), LinkError>;

    /// The next reply, in the order the requests were sent. It waits until `until` at most, or for
    /// ever when that is `None`. `Ok(None)` means no reply came by then; `Err(LinkError::NoCore)`
    /// means the core has closed the connection.
    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError>;
}
