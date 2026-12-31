//! Builds the tool server feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`ToolServer`] is the feature as its commands and queries take it, as their first
//! argument: the workspace each tool reads and changes, the agents that say which session may
//! call which tool, the list that a search looks in, the documents that the person's buffer is one of, the link that
//! carries each session's lines,
//! and the program that started this
//! process, for a bridge. The ways of building it say which adapters are used: the program's
//! `main.rs` calls [`ToolServer::real`], a test calls [`ToolServer::in_memory`], or
//! [`ToolServer::in_memory_with_sessions`] when it connects agents.
//! This is the only file of the feature that names an adapter.

use std::sync::Arc;

use crate::agents::main::Agents;
use crate::definitions::main::Definitions;
use crate::documents::main::Documents;

use crate::platform::ports::core_sockets::CoreSockets;
use crate::tool_server::internals::adapters::in_memory_parent_program::InMemoryParentProgram;
use crate::tool_server::internals::adapters::in_memory_session_link::{
    AfterItsLines, InMemorySessionLink,
};
use crate::tool_server::internals::adapters::parent_process::ParentProcess;
use crate::tool_server::internals::adapters::socket_session_link::SocketSessionLink;
use crate::tool_server::internals::ports::parent_program::ParentProgram;
use crate::tool_server::internals::ports::session_link::{SessionLink, SessionListener};
use crate::workspace::main::Workspace;

pub use crate::tool_server::internals::adapters::in_memory_session_link::TestSession;

pub struct ToolServer {
    /// The workspace that every other tool calls.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions connected now, which say what each may call.
    pub(super) agents: Arc<Agents>,
    /// The list of the repository, which `find` and `search` look in.
    pub(super) definitions: Arc<Definitions>,
    /// The documents. The tools of the person's buffer list and change what `main` shows.
    pub(super) documents: Arc<Documents>,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) parent_program: Arc<dyn ParentProgram>,
    pub(super) session_link: Arc<dyn SessionLink>,
}

/// A core that listens for sessions: what the `listen_for_sessions` command gives, and the
/// `serve_tools` and `stop_serving` commands need. An agent that connects before `serve_tools`
/// waits for its replies. Dropping it ends the listening.
pub struct SessionListening(pub(super) Box<dyn SessionListener>);

impl ToolServer {
    /// The feature as the running core uses it, with its real adapters. `sockets` are those of the
    /// repository's core: the core listens on the one for tools, and `bridge` connects to it. Which
    /// process started this one is noted here, so it is built as the program starts.
    pub fn real(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        definitions: Arc<Definitions>,
        documents: Arc<Documents>,
        sockets: Arc<dyn CoreSockets>,
    ) -> Self {
        Self {
            workspace,
            agents,
            definitions,
            documents,
            // Each port's real adapter.
            parent_program: Arc::new(ParentProcess::noted_now()),
            session_link: Arc::new(SocketSessionLink::over(sockets)),
        }
    }

    /// The feature as a test uses it: on the given workspace and agents, which are themselves
    /// in memory, so nothing touches the disk, the network or the real clock. A search waits for a reading of
    /// `definitions`: a test without a thread that reads calls `end_readings` first.
    pub fn in_memory(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        definitions: Arc<Definitions>,
        documents: Arc<Documents>,
    ) -> Self {
        Self::in_memory_with_sessions(workspace, agents, definitions, documents).0
    }

    /// The feature as [`ToolServer::in_memory`] builds it, and the agents' ends of its link, from
    /// which a test connects sessions and runs a bridge.
    pub fn in_memory_with_sessions(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        definitions: Arc<Definitions>,
        documents: Arc<Documents>,
    ) -> (Self, TestSessions) {
        let clients = TestSessions {
            link: Arc::default(),
            parent_program: Arc::default(),
        };
        let tool_server = Self {
            workspace,
            agents,
            definitions,
            documents,
            // Each port's in-memory double.
            parent_program: Arc::clone(&clients.parent_program) as Arc<dyn ParentProgram>,
            session_link: Arc::clone(&clients.link) as Arc<dyn SessionLink>,
        };
        (tool_server, clients)
    }
}

/// The agents' side of a tool server built by [`ToolServer::in_memory_with_sessions`]: a test
/// connects to it as an agent does, and says what a bridge finds on its input.
pub struct TestSessions {
    link: Arc<InMemorySessionLink>,
    parent_program: Arc<InMemoryParentProgram>,
}

impl TestSessions {
    /// Connects one more agent. Its lines are answered once `serve_tools` runs. With no core
    /// listening, or one that has stopped, the connection has ended already: `next_reply` gives
    /// `None`.
    pub fn connect(&self) -> TestSession {
        self.link.connect()
    }

    /// Sets the lines the next `bridge` finds on its input, each without its line end. The input
    /// ends after them.
    pub fn run_bridge_with(&self, lines: &[&str]) {
        self.link.set_bridge_input(lines, AfterItsLines::Ends);
    }

    /// As [`TestSessions::run_bridge_with`], but the input stays open, so only the core can end the
    /// bridge.
    pub fn run_bridge_left_open_with(&self, lines: &[&str]) {
        self.link.set_bridge_input(lines, AfterItsLines::StaysOpen);
    }

    /// The lines the last `bridge` gave on its output, once it has returned.
    pub fn bridge_output(&self) -> Vec<String> {
        self.link.bridge_output()
    }

    /// How often a bridge asked the program that started it to end.
    pub fn times_the_agent_was_asked_to_end(&self) -> usize {
        self.parent_program.times_asked_to_end()
    }
}
