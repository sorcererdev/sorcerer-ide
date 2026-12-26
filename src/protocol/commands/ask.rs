//! The `ask` command of the protocol feature: sends one more request on a connection that `watch`
//! opened.

use crate::protocol::main::Watched;
use crate::protocol::messages::{LinkError, Request};

/// The `ask` command: sends `request` on the connection `watched` and returns once it is sent,
/// without waiting for the reply. Replies come with `next_reply`, in the order the requests were
/// sent.
///
/// For example, after `watch(protocol, "main")`, asking an `AddBlock` of the file's own node and
/// then a `DocumentText` of `main` gives two replies: the block added, then `main` with one block.
/// A connection the core has closed gives `LinkError::NoCore`, here or at the next reply.
pub fn ask(watched: &Watched, request: &Request) -> Result<(), LinkError> {
    watched.0.ask(request)
}
