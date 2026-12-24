//! Builds the protocol feature: with its real adapters when the core runs, or with in-memory
//! doubles for tests.
//!
//! [`Protocol`] is the feature as its commands take it, as their first argument: the workspace
//! every request is answered from, and the link that carries requests and replies. The two ways
//! of building it say which adapter fills the link: the program's `main.rs` calls
//! [`Protocol::real`], a test calls [`Protocol::in_memory`]. This is the only file of the feature
//! that names an adapter.
use crate::protocol::internals::adapters::in_memory_link::InMemoryLink;
use crate::protocol::internals::adapters::unix_socket_link::{self, UnixSocketLink};
use crate::protocol::internals::ports::link::Link;
use crate::workspace::main::Workspace;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Protocol {
    /// The workspace each request is answered from.
    pub(super) workspace: Arc<Workspace>,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) link: Arc<dyn Link>,
}

impl Protocol {
    /// The feature as the running core uses it, with its real adapters. `root` is the repository's
    /// root, which names the socket's file: the core serves on it and a client sends to it.
    pub fn real(workspace: Arc<Workspace>, root: &Path) -> Self {
        Self {
            workspace,
            // Each port's real adapter.
            link: Arc::new(UnixSocketLink::for_root(root)),
        }
    }

    /// The real feature with its socket in `folder` instead of the system's runtime or temporary
    /// folder, for tests: each test keeps its socket in its own temporary folder. `root` is used
    /// as given.
    pub fn real_with_socket_folder(workspace: Arc<Workspace>, root: &Path, folder: &Path) -> Self {
        Self {
            workspace,
            link: Arc::new(UnixSocketLink::in_folder(folder, root)),
        }
    }

    /// Where the core for the repository at `root` has its socket, whether or not it is serving.
    /// The adapter works it out; see its `socket_path` for the folder and the name.
    pub fn socket_path(root: &Path) -> PathBuf {
        unix_socket_link::socket_path(root)
    }

    /// Where the core built by [`Protocol::real_with_socket_folder`] with the same `folder` and
    /// `root` has its socket.
    pub fn socket_path_in(folder: &Path, root: &Path) -> PathBuf {
        unix_socket_link::socket_path_in(folder, root)
    }

    /// The feature with an in-memory double for every adapter, for tests: nothing touches the
    /// disk, the network or the real clock, so a test is fast, deterministic and isolated.
    pub fn in_memory(workspace: Arc<Workspace>) -> Self {
        Self {
            workspace,
            // Each port's in-memory double.
            link: Arc::new(InMemoryLink::default()),
        }
    }
}
