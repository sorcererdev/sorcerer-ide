//! The `close_watching` command of the protocol feature: closes the connections that watch a document,
//! so that each client starts again from the document as it is.

use crate::protocol::main::Protocol;

/// The `close_watching` command: closes every connection that watches a document. Each client can read
/// what was in line, and then gets `LinkError::NoCore`; it may watch again at once.
///
/// It is for when a change could not be told: a client would wait for ever for the number that is
/// missing. With `(` pushed as change 1 and then `close_watching`, a window reads change 1 and the
/// end, watches again, and gets the document with all that was changed since. An answer that is still
/// being worked out is not sent, so a client cannot know whether that request was done.
///
/// It returns at once, and never waits for a client to read. With nobody watching, or no core
/// listening, nothing happens.
pub fn close_watching(protocol: &Protocol) {
    protocol.link.close_the_watching();
}
