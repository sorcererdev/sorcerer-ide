//! The link to the core that serves a repository, over its socket.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{
    ask::ask, close_watched::close_watched, next_message::next_message, watch::watch,
};
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{LinkError, Message, Request};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::ToolsOfTasks;
use sorcerer_ide::tasks::main::Tasks;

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
        Self::watching_over(root, UnixCoreSockets::for_root(root), document)
    }

    /// As [`SocketCoreLink::watching`], but the core's sockets are the ones in `folder` rather
    /// than in the user's own folder for them. For tests, which keep their sockets in a
    /// temporary folder of their own.
    pub fn watching_in_folder(
        folder: &Path,
        root: &Path,
        document: &str,
    ) -> Result<SocketCoreLink, LinkError> {
        Self::watching_over(root, UnixCoreSockets::in_folder(folder, root), document)
    }

    fn watching_over(
        root: &Path,
        sockets: UnixCoreSockets,
        document: &str,
    ) -> Result<SocketCoreLink, LinkError> {
        let watched = watch(&client_of_the_core_at(root, sockets), document)?;
        Ok(SocketCoreLink { watched })
    }
}

/// The protocol's client side for the repository at `root`, built as the core's program builds
/// it for `send`: only its link is used, so its workspace and agents stay empty.
fn client_of_the_core_at(root: &Path, sockets: UnixCoreSockets) -> Protocol {
    let (workspace, _) = Workspace::real(root.to_path_buf());
    let workspace = Arc::new(workspace);
    let agents = Arc::new(Agents::real(root));
    let documents = Arc::new(Documents::real(Arc::clone(&workspace), root));
    let definitions = Arc::new(Definitions::real(Arc::clone(&workspace)));
    let review = Arc::new(Review::real(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        root,
    ));
    let tasks = Arc::new(Tasks::real(
        Arc::clone(&documents),
        Arc::clone(&agents),
        ToolsOfTasks::default(),
    ));
    Protocol::real(
        workspace,
        agents,
        documents,
        definitions,
        review,
        tasks,
        Arc::new(sockets),
    )
}

impl CoreLink for SocketCoreLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        ask(&self.watched, request)
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        next_message(&self.watched, until)
    }

    fn close(&self) {
        close_watched(&self.watched);
    }
}
