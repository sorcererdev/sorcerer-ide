//! Builds the tool server feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`ToolServer`] is the feature as its commands and queries take it, as their first
//! argument: the workspace each tool reads and changes, and the agents that say which session
//! may call which tool. It holds no port of its own yet, so it has one way of being built.

use std::sync::Arc;

use crate::agents::main::Agents;
use crate::workspace::main::Workspace;

pub struct ToolServer {
    /// The workspace each tool calls.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions connected now, which say what each may call.
    pub(super) agents: Arc<Agents>,
}

impl ToolServer {
    /// The feature as a test uses it: on the given workspace and agents, which are themselves
    /// in memory, so nothing touches the disk, the network or the real clock.
    pub fn in_memory(workspace: Arc<Workspace>, agents: Arc<Agents>) -> Self {
        Self { workspace, agents }
    }
}
