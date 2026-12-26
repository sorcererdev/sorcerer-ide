//! Builds the protocol feature: with its real adapters when the core runs, or with in-memory
//! doubles for tests.
//!
//! [`Protocol`] is the feature as its commands take it, as their first argument: the workspace,
//! the agents and the documents that requests are answered from, and the link that carries
//! requests and replies. The two ways of building it say which adapter fills the link: the
//! program's `main.rs` calls [`Protocol::real`], a test calls [`Protocol::in_memory`]. This is
//! the only file of the feature that names an adapter.

use crate::agents::main::Agents;

use crate::documents::main::Documents;
use crate::platform::ports::core_sockets::CoreSockets;
use crate::protocol::internals::adapters::in_memory_link::InMemoryLink;
use crate::protocol::internals::adapters::socket_link::SocketLink;
use crate::protocol::internals::ports::link::{Link, RequestListener, Watching};
use crate::workspace::main::Workspace;
use std::sync::Arc;

pub struct Protocol {
    /// The workspace each request is answered from.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions connected now, which `sessions` reports.
    pub(super) agents: Arc<Agents>,
    /// The documents, built over the same workspace, which `watch`, `document` and `add` use.
    pub(super) documents: Arc<Documents>,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) link: Arc<dyn Link>,
}

/// A core that listens but does not answer yet: what the `listen` command gives and the `serve`
/// command needs. A client that sends meanwhile waits for its reply. Dropping it ends the
/// listening.
pub struct Listening(pub(super) Box<dyn RequestListener>);

/// A connection to the core that stays open: what the `watch` command gives, and what `ask` and
/// `next_message` take, and `next_reply`. Dropping it closes the connection, and the core goes on
/// serving the others.
pub struct Watched(pub(super) Box<dyn Watching>);

impl Protocol {
    /// The feature as the running core uses it, with its real adapters. `sockets` are those of the
    /// repository's core: the core listens on the one for requests, and a client sends to it.
    pub fn real(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        sockets: Arc<dyn CoreSockets>,
    ) -> Self {
        Self {
            workspace,
            agents,
            documents,
            // Each port's real adapter.
            link: Arc::new(SocketLink::over(sockets)),
        }
    }

    /// The feature with an in-memory double for every adapter, for tests: nothing touches the disk
    /// or the network, and only a wait for a reply with a deadline reads the system's steady clock,
    /// so a test is fast, deterministic and isolated.
    pub fn in_memory(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
    ) -> Self {
        Self {
            workspace,
            agents,
            documents,
            // Each port's in-memory double.
            link: Arc::new(InMemoryLink::default()),
        }
    }
}
