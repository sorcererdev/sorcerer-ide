//! Builds the tool server feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`ToolServer`] is the feature as its commands and queries take it, as their first
//! argument: the workspace each tool reads and changes, the agents that say which session may
//! call which tool, and the link that carries each session's lines. The ways of building it say
//! which adapter fills the link: the program's `main.rs` calls [`ToolServer::real`], a test calls
//! [`ToolServer::in_memory`], or [`ToolServer::in_memory_with_sessions`] when it connects agents.
//! This is the only file of the feature that names an adapter.

use std::sync::Arc;

use crate::agents::main::Agents;
use crate::platform::ports::core_sockets::CoreSockets;
use crate::tool_server::internals::adapters::in_memory_session_link::InMemorySessionLink;
use crate::tool_server::internals::adapters::socket_session_link::SocketSessionLink;
use crate::tool_server::internals::ports::session_link::{SessionLink, SessionListener};
use crate::workspace::main::Workspace;

pub use crate::tool_server::internals::adapters::in_memory_session_link::TestSession;

pub struct ToolServer {
    /// The workspace each tool calls.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions connected now, which say what each may call.
    pub(super) agents: Arc<Agents>,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) session_link: Arc<dyn SessionLink>,
}

/// A core that listens for sessions: what the `listen_for_sessions` command gives, and the
/// `serve_tools` and `stop_serving` commands need. An agent that connects before `serve_tools`
/// waits for its replies. Dropping it ends the listening.
pub struct SessionListening(pub(super) Box<dyn SessionListener>);

impl ToolServer {
    /// The feature as the running core uses it, with its real adapters. `sockets` are those of the
    /// repository's core: the core listens on the one for tools, and `bridge` connects to it.
    pub fn real(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        sockets: Arc<dyn CoreSockets>,
    ) -> Self {
        Self {
            workspace,
            agents,
            // Each port's real adapter.
            session_link: Arc::new(SocketSessionLink::over(sockets)),
        }
    }

    /// The feature as a test uses it: on the given workspace and agents, which are themselves
    /// in memory, so nothing touches the disk, the network or the real clock.
    pub fn in_memory(workspace: Arc<Workspace>, agents: Arc<Agents>) -> Self {
        Self::in_memory_with_sessions(workspace, agents).0
    }

    /// The feature as [`ToolServer::in_memory`] builds it, and the agents' ends of its link, from
    /// which a test connects sessions and runs a bridge.
    pub fn in_memory_with_sessions(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
    ) -> (Self, TestSessions) {
        let link = Arc::new(InMemorySessionLink::default());
        let tool_server = Self {
            workspace,
            agents,
            // Each port's in-memory double.
            session_link: Arc::clone(&link) as Arc<dyn SessionLink>,
        };
        (tool_server, TestSessions(link))
    }
}

/// The agents' side of a tool server built by [`ToolServer::in_memory_with_sessions`]: a test
/// connects to it as an agent does, and says what a bridge finds on its input.
pub struct TestSessions(Arc<InMemorySessionLink>);

impl TestSessions {
    /// Connects one more agent. Its lines are answered once `serve_tools` runs. With no core
    /// listening, or one that has stopped, the connection has ended already: `next_reply` gives
    /// `None`.
    pub fn connect(&self) -> TestSession {
        self.0.connect()
    }

    /// Sets the lines the next `bridge` finds on its input, each without its line end. The input
    /// ends after them.
    pub fn run_bridge_with(&self, lines: &[&str]) {
        self.0.set_bridge_input(lines);
    }

    /// The lines the last `bridge` gave on its output, once it has returned.
    pub fn bridge_output(&self) -> Vec<String> {
        self.0.bridge_output()
    }
}
