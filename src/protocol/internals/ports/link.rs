//! The link port of the protocol feature: carries a request from a client to the running core and
//! the reply back.

use crate::protocol::messages::{LinkError, Reply, Request};

/// The link port: carries a request from a client to the running core and the reply back.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs,
/// `main.rs` fills it with a Unix socket; in tests, with an in-memory link.
pub trait Link: Send + Sync {
    /// Takes requests, one at a time, and sends back what `answer` gives, until it has answered
    /// one whose reply ends serving. Returns `Ok(())` then.
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError>;

    /// Sends one request to the serving core and waits for its reply. With no core serving it
    /// gives `NoCore`.
    fn send(&self, request: &Request) -> Result<Reply, LinkError>;
}
