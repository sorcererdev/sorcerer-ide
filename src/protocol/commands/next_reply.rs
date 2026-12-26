//! The `next_reply` command of the protocol feature: takes the next reply off a connection that
//! `watch` opened.

use std::time::Instant;

use crate::protocol::main::Watched;
use crate::protocol::messages::{LinkError, Message, Reply};

/// The `next_reply` command: the next reply on the connection `watched`, in the order the
/// requests were sent, the reply to `Watch` first. Pushes that come before it are dropped, so it is
/// for a client that has no use for them; `next_message` gives both.
///
/// It waits until the moment `until` at most, and `None` waits for ever. `Ok(None)` means no reply
/// came by then: with `until` already past and nothing asked, that is what it gives at once.
/// `Err(LinkError::NoCore)` means the core has closed the connection, because it stopped or
/// refused the watch; every call after that gives it too.
pub fn next_reply(watched: &Watched, until: Option<Instant>) -> Result<Option<Reply>, LinkError> {
    loop {
        match watched.0.next(until)? {
            Some(Message::Reply(reply)) => return Ok(Some(reply)),
            Some(Message::Push(_)) => {}
            None => return Ok(None),
        }
    }
}
