//! The `listen` command of the protocol feature: makes the core reachable, before it serves.

use crate::protocol::main::{Listening, Protocol};
use crate::protocol::messages::LinkError;

/// The `listen` command: starts to listen for requests. From then on a client that sends one
/// finds the core, and waits until the `serve` command, which takes the [`Listening`], answers.
///
/// So the program says "serving" between the two, and it is true. With another core serving the
/// same repository it gives `LinkError::AlreadyServing`, and nothing is said.
pub fn listen(protocol: &Protocol) -> Result<Listening, LinkError> {
    protocol.link.listen().map(Listening)
}
