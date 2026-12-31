//! The `push` command of the protocol feature: tells what became of the documents to the connections
//! that watch them.

use crate::documents::DocumentEvent;
use crate::protocol::commands::answer::{wire_block, wire_block_change};
use crate::protocol::main::Protocol;
use crate::protocol::messages::Push;

/// The `push` command: tells each of `events`, in order, to every connection that watches its
/// document. In the running core `events` are what `tell` hands over, and `pass_told_on` calls this.
///
/// It puts them in each connection's queue and returns: it never waits for a client to read. With two
/// windows watching `main` and `(` typed in one of them, both are told `block_changed`, and the one
/// that typed reads the reply to its request first. With nobody watching, or no core listening,
/// nothing happens.
pub fn push(protocol: &Protocol, events: Vec<DocumentEvent>) {
    // A block that is told in full says what is to review in its file, which `tell_to_review` may tell too.
    let _one_at_a_time = protocol.one_telling_at_a_time();
    for event in events {
        protocol.link.push(&push_of(protocol, event));
    }
}

/// The event as it is told: its kind, and the document it is about.
fn push_of(protocol: &Protocol, event: DocumentEvent) -> Push {
    match event {
        DocumentEvent::BlockChanged { document, change } => Push::BlockChanged {
            document: document.to_string(),
            change: wire_block_change(change),
        },
        DocumentEvent::FileSaved {
            document,
            file,
            version,
            author,
        } => Push::FileSaved {
            document: document.to_string(),
            file: file.as_str().to_string(),
            version: version.to_string(),
            author: author.to_string(),
        },
        DocumentEvent::BlockLost {
            document,
            block,
            list,
        } => Push::BlockLost {
            document: document.to_string(),
            block,
            list: list.0,
        },
        DocumentEvent::BlocksChanged {
            document,
            list,
            order,
            blocks,
            by,
        } => Push::BlocksChanged {
            document: document.to_string(),
            list: list.0,
            order: order.into_iter().map(|number| number.0).collect(),
            blocks: blocks
                .into_iter()
                .map(|block| wire_block(protocol, block))
                .collect(),
            by,
        },
    }
}
