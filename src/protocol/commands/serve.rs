//! The `serve` command of the protocol feature: takes requests from clients and answers each.

use crate::protocol::commands::answer::answer;
use crate::protocol::main::{Listening, Protocol};
use crate::protocol::messages::LinkError;

/// The `serve` command: answers every request that arrives on `listening`, which the `listen`
/// command gave, until it has answered a `Stop` that was done. Then it ends the listening and
/// returns `Ok(())`.
///
/// With a client sending `Nodes` and then `Stop { discard: false }` on a workspace with nothing
/// unsaved, it answers both and returns `Ok(())`.
pub fn serve(protocol: &Protocol, listening: Listening) -> Result<(), LinkError> {
    listening.0.serve(&|request| answer(protocol, request))
}
