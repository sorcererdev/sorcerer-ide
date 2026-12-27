//! The `close_watched` command of the protocol feature: closes a connection that watches a document, from
//! the client's end.

use crate::protocol::main::Watched;

/// The `close_watched` command: closes the connection `watched` at once, from any thread, also while
/// others use it.
///
/// Dropping a `Watched` closes it too, but where two threads share one that takes both of them. With one
/// thread waiting in `next_message` and one in `ask`, whose request the core does not read, this frees
/// both: the first gets `LinkError::NoCore`, and the second an error. So does whatever is asked later.
///
/// The core goes on serving, and the client may watch again. A request that was asked but not yet answered
/// may have been done or not.
pub fn close_watched(watched: &Watched) {
    watched.0.close();
}
