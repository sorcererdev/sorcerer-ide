//! The `next_message` command of the protocol feature: takes the next reply or push off a connection
//! that `watch` opened.

use std::time::Instant;

use crate::protocol::main::Watched;
use crate::protocol::messages::{LinkError, Message};

/// The `next_message` command: the next line from the core on the connection `watched`, a reply or a
/// push, in the order the core sent them.
///
/// A window that types `(` reads the reply to it, and then the push of the same change, which it
/// skips by its number. It waits as [`next_reply`] does: until the moment `until` at most, which gives
/// `Ok(None)`, and `None` waits for ever. `Err(LinkError::NoCore)` means the core has closed the
/// connection. It does so when it stops, when it could not tell of a change (see `close_watching`), and
/// when a client does not keep up: when it has taken nothing for 30 seconds while a line waits for it,
/// or more than 10,000 lines or 64 MiB (see `Link`) wait for it. The client then opens a new one and
/// reads the document again.
///
/// [`next_reply`]: crate::protocol::commands::next_reply::next_reply
pub fn next_message(
    watched: &Watched,
    until: Option<Instant>,
) -> Result<Option<Message>, LinkError> {
    watched.0.next(until)
}
