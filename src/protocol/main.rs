//! Builds the protocol feature: with its real adapters when the core runs, or with in-memory
//! doubles for tests.
//!
//! [`Protocol`] is the feature as its commands take it, as their first argument: the workspace,
//! the agents, the documents, the definitions, the review and the tasks that requests are answered from, and the link
//! that carries requests and replies. The two ways of building it say which adapter fills the link: the
//! program's `main.rs` calls [`Protocol::real`], a test calls [`Protocol::in_memory`]. This is
//! the only file of the feature that names an adapter.

use crate::agents::main::Agents;

use crate::definitions::main::Definitions;
use crate::documents::main::Documents;
use crate::history::main::History;
use crate::notes::main::Notes;
use crate::platform::ports::core_sockets::CoreSockets;
use crate::protocol::internals::adapters::in_memory_link::InMemoryLink;
use crate::protocol::internals::adapters::socket_link::SocketLink;
use crate::protocol::internals::ports::link::{Link, RequestListener, Watching};
use crate::protocol::messages::WireTask;
use crate::review::main::Review;
use crate::tasks::main::Tasks;
use crate::workspace::main::Workspace;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub struct Protocol {
    /// The workspace each request is answered from.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions connected now, which `sessions` reports.
    pub(super) agents: Arc<Agents>,
    /// The documents, built over the same workspace, which `watch`, `document` and `add` use.
    pub(super) documents: Arc<Documents>,
    /// The list of the repository, built over the same workspace, which `find` searches.
    pub(super) definitions: Arc<Definitions>,
    /// What is to review, built over the workspace, the agents and the documents.
    pub(super) review: Arc<Review>,
    /// The tasks that agents were given, built over the same documents and agents.
    pub(super) tasks: Arc<Tasks>,
    /// The person's notes, built here over the same parts, as they have nothing of their own to share.
    pub(super) notes: Notes,
    /// The history of what is done to the files, which only a core that serves has anything in.
    pub(super) history: Option<Arc<History>>,
    /// The tasks as they were pushed last, behind the lock of whoever tells.
    telling: Mutex<Vec<WireTask>>,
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
        definitions: Arc<Definitions>,
        review: Arc<Review>,
        tasks: Arc<Tasks>,
        sockets: Arc<dyn CoreSockets>,
    ) -> Self {
        Self {
            notes: Notes::over(
                Arc::clone(&workspace),
                Arc::clone(&documents),
                Arc::clone(&tasks),
                Arc::clone(&review),
            ),
            workspace,
            agents,
            documents,
            definitions,
            review,
            tasks,
            history: None,
            telling: Mutex::default(),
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
        definitions: Arc<Definitions>,
        review: Arc<Review>,
        tasks: Arc<Tasks>,
    ) -> Self {
        Self {
            notes: Notes::over(
                Arc::clone(&workspace),
                Arc::clone(&documents),
                Arc::clone(&tasks),
                Arc::clone(&review),
            ),
            workspace,
            agents,
            documents,
            definitions,
            review,
            tasks,
            history: None,
            telling: Mutex::default(),
            // Each port's in-memory double.
            link: Arc::new(InMemoryLink::default()),
        }
    }

    /// The same with a history to ask. Without one, each request for the history is refused as `no_history`: that is so for a
    /// test that asks for none.
    pub fn with_the_history(self, history: Arc<History>) -> Self {
        Self {
            history: Some(history),
            ..self
        }
    }

    /// Held by whoever reads what is to review, or the tasks, and pushes it, from the reading to the last push. Otherwise another
    /// thread could push something newer in between, and the older one would be the last that a window is told.
    ///
    /// It is taken before the review's lock and the tasks', and after that of `tell`. It gives the tasks as they were pushed
    /// last: whoever pushes them puts those of now there.
    pub(super) fn one_telling_at_a_time(&self) -> MutexGuard<'_, Vec<WireTask>> {
        self.telling.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
