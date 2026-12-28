//! The `pass_told_on` command of the protocol feature: tells the connections that watch what the
//! documents have to tell.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use crate::documents::DocumentEvent;
use crate::documents::commands::tell::tell;
use crate::protocol::commands::close_watching::close_watching;
use crate::protocol::commands::push::push;
use crate::protocol::main::Protocol;

/// The `pass_told_on` command: pushes all that waits to be told of the documents, in the order it
/// happened, to the connections that watch.
///
/// It is called after each command of `documents` that may tell something, by the thread that called
/// that: the one that answers `AddBlock`, and the one that has the documents follow a change. Either may
/// push what the other put in line. With block 2 added by one client and block 3 by another, every window
/// is told of the list `[1, 2]` and then of `[1, 2, 3]`.
///
/// It never waits for a client to read, only for another thread that pushes.
///
/// A panic goes on to the caller. By then the connections that watch are closed, as `close_watching`
/// does: some of what was in line may be told to nobody, and a client that watches again reads the
/// document as it is.
pub fn pass_told_on(protocol: &Protocol) {
    tell(&protocol.documents, |events| {
        push_or_close_the_watching(protocol, events);
    });
}

fn push_or_close_the_watching(protocol: &Protocol, events: Vec<DocumentEvent>) {
    // Unwinding is safe: a push only puts a line in the queues, and those are whole after a panic.
    let pushed = catch_unwind(AssertUnwindSafe(|| push(protocol, events)));
    if let Err(panic) = pushed {
        close_watching(protocol);
        resume_unwind(panic);
    }
}
