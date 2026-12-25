//! The link to the core that serves a repository, over its socket.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{ask::ask, next_reply::next_reply, watch::watch};
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{LinkError, Reply, Request};
use sorcerer_ide::workspace::main::Workspace;

use crate::link::core_link::CoreLink;

/// A connection over the socket to the core serving one repository, watching one document.
/// Dropping it closes the connection; the core goes on serving.
pub struct SocketCoreLink {
    watched: Watched,
}

impl SocketCoreLink {
    /// Opens a connection to the core that serves the repository at `root`, and sends
    /// `Watch { document }` on it. The document is the first reply. With no core serving it gives
    /// `LinkError::NoCore`; on a system without Unix sockets, `LinkError::NotOnThisSystem`.
    pub fn watching(root: &Path, document: &str) -> Result<SocketCoreLink, LinkError> {
        let watched = watch(&client_of_the_core_at(root), document)?;
        Ok(SocketCoreLink { watched })
    }
}

/// The protocol's client side for the repository at `root`, built as the core's program builds
/// it for `send`: only its link is used, so its workspace and agents stay empty.
fn client_of_the_core_at(root: &Path) -> Protocol {
    let workspace = Arc::new(Workspace::real(root.to_path_buf()));
    let agents = Arc::new(Agents::real());
    let documents = Arc::new(Documents::real(Arc::clone(&workspace)));
    let sockets = Arc::new(UnixCoreSockets::for_root(root));
    Protocol::real(workspace, agents, documents, sockets)
}

impl CoreLink for SocketCoreLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        ask(&self.watched, request)
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError> {
        next_reply(&self.watched, until)
    }
}
