//! The `watch` command of the protocol feature: opens a connection to the core that stays open,
//! and asks for a document on it.

use crate::protocol::main::{Protocol, Watched};
use crate::protocol::messages::LinkError;

/// The `watch` command: opens a connection to the serving core that stays open, and sends
/// `Watch { document }` on it. The core's reply to that is the first [`next_reply`] on the
/// connection; later requests go with [`ask`].
///
/// With nothing yet in `main`, `watch(protocol, "main")` and then `next_reply` gives the document
/// `main` with no blocks. A name the core refuses, such as `Main!`, gives the refusal
/// `bad_document_name` first, and then `NoCore`: the core closes a refused watch after its reply.
/// With no core serving it gives `LinkError::NoCore` at once.
///
/// [`next_reply`]: crate::protocol::commands::next_reply::next_reply
/// [`ask`]: crate::protocol::commands::ask::ask
pub fn watch(protocol: &Protocol, document: &str) -> Result<Watched, LinkError> {
    protocol.link.watch(document).map(Watched)
}
