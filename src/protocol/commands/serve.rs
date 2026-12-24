//! The `serve` command of the protocol feature: takes requests from clients and answers each.

use crate::protocol::commands::answer::answer;
use crate::protocol::main::Protocol;
use crate::protocol::messages::LinkError;

/// The `serve` command: answers every request that arrives, one at a time, until it has answered
/// a `Stop` that was done. Then it returns `Ok(())`.
///
/// With a client sending `Nodes` and then `Stop { discard: false }` on a workspace with nothing
/// unsaved, it answers both and returns `Ok(())`.
pub fn serve(protocol: &Protocol) -> Result<(), LinkError> {
    protocol.link.serve(&|request| answer(protocol, request))
}
