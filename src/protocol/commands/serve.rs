//! The `serve` command of the protocol feature: takes requests from clients and answers each.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::protocol::commands::answer::answer;
use crate::protocol::main::{Listening, Protocol};
use crate::protocol::messages::{LinkError, Reply, Request, WireRefusal};

/// The `serve` command: answers every request that arrives on `listening`, which the `listen`
/// command gave, until it has answered a `Stop` that was done. Then it ends the listening and
/// returns `Ok(())`.
///
/// With a client sending `Nodes` and then `Stop { discard: false }` on a workspace with nothing
/// unsaved, it answers both and returns `Ok(())`.
///
/// A panic while answering one request ends that request only: the client gets a refusal with the
/// reason `core_fault`, and the core goes on with the next. With a `Nodes` that panics and then a
/// `Nodes` that does not, the first is refused and the second answered.
pub fn serve(protocol: &Protocol, listening: Listening) -> Result<(), LinkError> {
    listening
        .0
        .serve(&|request| answer_or_refuse_a_fault(protocol, request))
}

fn answer_or_refuse_a_fault(protocol: &Protocol, request: Request) -> Reply {
    // Asserting that unwinding is safe holds for what the workspace keeps in memory: it is swapped
    // in whole, and a lock a panic poisoned is taken over. It does not hold for the disk: a save
    // that panics between two files may have written the first. The workspace still lists that
    // file as unsaved, so `status` shows it and `discard` settles it.
    catch_unwind(AssertUnwindSafe(|| answer(protocol, request))).unwrap_or_else(|_| core_fault())
}

fn core_fault() -> Reply {
    Reply::Refused(WireRefusal {
        reason: "core_fault".to_string(),
        text: "the core failed on this request. `sorcerer-ide status` lists what is unsaved."
            .to_string(),
        now: None,
        files: Vec::new(),
    })
}
