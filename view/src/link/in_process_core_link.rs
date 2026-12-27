//! The link to a core served in this process.

use std::time::Instant;

use sorcerer_ide::protocol::commands::{
    ask::ask, close_watched::close_watched, next_message::next_message, watch::watch,
};
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{LinkError, Message, Request};

use crate::link::core_link::CoreLink;
use crate::link::in_process_core::InProcessCore;

/// A connection to an [`InProcessCore`] that watches one document. Dropping it closes the
/// connection; the core goes on serving.
pub struct InProcessCoreLink {
    watched: Watched,
}

impl InProcessCoreLink {
    /// Opens a connection to `core` and sends `Watch { document }` on it. The document is the
    /// first reply. A core that has stopped gives `LinkError::NoCore`.
    pub fn watching(core: &InProcessCore, document: &str) -> Result<InProcessCoreLink, LinkError> {
        let watched = watch(core.protocol(), document)?;
        Ok(InProcessCoreLink { watched })
    }
}

impl CoreLink for InProcessCoreLink {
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
