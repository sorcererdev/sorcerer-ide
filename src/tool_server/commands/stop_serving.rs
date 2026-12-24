//! The `stop_serving` command of the tool server feature: ends every session and the serving of
//! new ones.

use crate::tool_server::main::{SessionListening, ToolServer};

/// The `stop_serving` command: no more agents are taken, and every open session ends, also one
/// that has waited an hour for its next line. A reply being sent is still sent. The `serve_tools`
/// command on the same `listening` returns once the last session is closed.
///
/// With sessions 1 and 2 idle, both end and `serve_tools` returns `Ok(())`. Called before
/// `serve_tools`, that returns at once.
pub fn stop_serving(_tool_server: &ToolServer, listening: &SessionListening) {
    listening.0.stop();
}
