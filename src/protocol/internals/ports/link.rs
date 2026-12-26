//! The link port of the protocol feature: carries a request from a client to the running core and
//! the reply back.

use std::time::Instant;

use crate::protocol::messages::{LinkError, Reply, Request};

/// The link port: carries a request from a client to the running core and the reply back.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs,
/// `main.rs` fills it with the core's sockets; in tests, with an in-memory link.
///
/// A connection carries one request and its reply, and is closed then, with one exception: a
/// connection whose first request is `Watch`, answered `Ok`, stays open. The core answers its
/// later requests in order, one reply each, with no limit on the time between them, until the
/// client closes it or the core stops. A refused `Watch` is closed after its reply, as any other.
pub trait Link: Send + Sync {
    /// Starts to listen for requests: from then on a client's request reaches this core, and waits
    /// until [`RequestListener::serve`] takes it. With a core listening already it gives
    /// `AlreadyServing`.
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError>;

    /// Sends one request to the serving core and waits for its reply. With no core serving it
    /// gives `NoCore`.
    fn send(&self, request: &Request) -> Result<Reply, LinkError>;

    /// Opens a connection that stays open, and sends `Watch { document }` on it. The reply is the
    /// first [`Watching::next`]. With no core serving it gives `NoCore`.
    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError>;
}

/// The client's end of a connection that `watch` opened. Dropping it closes the connection.
pub trait Watching: Send + Sync {
    /// Sends `request` on the connection, without waiting for its reply.
    fn ask(&self, request: &Request) -> Result<(), LinkError>;

    /// The next reply, in the order the requests were sent. `Ok(None)` when none came by `until`;
    /// `None` for `until` waits for ever. `Err(NoCore)` once the core has closed the connection.
    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError>;
}

/// The core's end of the link while it listens. Dropping it ends the listening.
pub trait RequestListener: Send + Sync {
    /// Takes requests and sends back what `answer` gives, until it has answered one whose reply
    /// ends serving. Returns `Ok(())` then, once every connection it took has ended, a watching
    /// one included. Requests may be answered at the same time, each on a thread of its own.
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError>;
}
