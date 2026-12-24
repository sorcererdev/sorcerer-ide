//! The link port of the protocol feature: carries a request from a client to the running core and
//! the reply back.

use crate::protocol::messages::{LinkError, Reply, Request};

/// The link port: carries a request from a client to the running core and the reply back.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs,
/// `main.rs` fills it with the core's sockets; in tests, with an in-memory link.
pub trait Link: Send + Sync {
    /// Starts to listen for requests: from then on a client's request reaches this core, and waits
    /// until [`RequestListener::serve`] takes it. With a core listening already it gives
    /// `AlreadyServing`.
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError>;

    /// Sends one request to the serving core and waits for its reply. With no core serving it
    /// gives `NoCore`.
    fn send(&self, request: &Request) -> Result<Reply, LinkError>;
}

/// The core's end of the link while it listens. Dropping it ends the listening.
pub trait RequestListener: Send + Sync {
    /// Takes requests and sends back what `answer` gives, until it has answered one whose reply
    /// ends serving. Returns `Ok(())` then. Requests may be answered at the same time, each on a
    /// thread of its own.
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError>;
}
