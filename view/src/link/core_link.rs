//! The link to the core as the view uses it: one connection that watches a document.

use std::time::Instant;

use sorcerer_ide::protocol::messages::{LinkError, Message, Request};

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

    /// The next message, in the order the core sent them: a reply, in the order the requests were
    /// sent, or a push, which tells of a change to the document. With `(` typed on this link, the
    /// reply to it comes first and the push of the same change after it.
    ///
    /// It waits until `until` at most, or for ever when that is `None`. `Ok(None)` means no message
    /// came by then; `Err(LinkError::NoCore)` means the core has closed the connection.
    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError>;

    /// Closes the connection at once, from any thread: a `next` that waits on another gets
    /// `Err(LinkError::NoCore)`, and an `ask` that waits for the core to read fails. So does every later
    /// `ask`. The core goes on serving.
    fn close(&self);
}
