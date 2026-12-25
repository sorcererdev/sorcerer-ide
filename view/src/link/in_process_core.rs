//! A core served in this process, on a thread of its own: what an in-process link watches.

use std::sync::Arc;
use std::thread::JoinHandle;

use sorcerer_ide::protocol::commands::{listen::listen, send::send, serve::serve};
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{LinkError, Request};

/// A core that serves `protocol` on a thread of its own, from [`InProcessCore::serving`] until it
/// is dropped. Any number of links may watch it, one after another or at once.
///
/// Dropping it stops the core, dropping any unsaved edits, and waits for the thread to end. A link
/// still watching it then gives `LinkError::NoCore`.
pub struct InProcessCore {
    protocol: Arc<Protocol>,
    serving: Option<JoinHandle<()>>,
}

impl InProcessCore {
    /// Starts to serve `protocol`, a protocol built `in_memory()`. Once this returns, a link that
    /// watches finds the core. With a core already serving it, it gives
    /// `LinkError::AlreadyServing`.
    pub fn serving(protocol: Arc<Protocol>) -> Result<InProcessCore, LinkError> {
        let listening = listen(&protocol)?;
        let served = Arc::clone(&protocol);
        let serving = std::thread::spawn(move || {
            // What serving gave matters to no one: the core is stopped either way.
            let _ = serve(&served, listening);
        });
        Ok(InProcessCore {
            protocol,
            serving: Some(serving),
        })
    }

    /// The protocol this core serves, for a link to watch.
    pub(super) fn protocol(&self) -> &Protocol {
        &self.protocol
    }
}

impl Drop for InProcessCore {
    fn drop(&mut self) {
        // A core that has stopped already refuses nothing worth reporting.
        let _ = send(&self.protocol, &Request::Stop { discard: true });
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}
