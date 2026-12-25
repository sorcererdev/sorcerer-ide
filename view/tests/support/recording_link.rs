//! A link to an in-process core that records every request the core sees on it, in order.

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use sorcerer_ide::protocol::messages::{LinkError, Reply, Request};
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core::InProcessCore;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;

/// An [`InProcessCoreLink`] that writes down what it carries to the core. The `Watch` the link
/// sends itself is the first request seen.
pub struct RecordingLink {
    link: InProcessCoreLink,
    seen: Mutex<Vec<Request>>,
}

impl RecordingLink {
    /// A link watching `document` on `core`, with the `Watch` already seen.
    pub fn watching(core: &InProcessCore, document: &str) -> Result<RecordingLink, LinkError> {
        let link = InProcessCoreLink::watching(core, document)?;
        let watch = Request::Watch {
            document: document.to_string(),
        };
        Ok(RecordingLink {
            link,
            seen: Mutex::new(vec![watch]),
        })
    }

    /// Every request the core has seen on this link, the first first.
    pub fn requests_seen(&self) -> Vec<Request> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl CoreLink for RecordingLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.clone());
        self.link.ask(request)
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError> {
        self.link.next(until)
    }
}
