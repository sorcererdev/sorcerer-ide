//! A core served in this process, on threads of its own: what an in-process link watches.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread::JoinHandle;

use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::protocol::commands::{listen::listen, push::push, send::send, serve::serve};
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{LinkError, Request};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::main::{Announced, Workspace};
use sorcerer_ide::workspace::{Event, FilePath};

/// What a core is served from. The `protocol` is built over the same `workspace` and `documents`,
/// and `announced` is what that workspace announces.
pub struct InProcessParts {
    pub protocol: Arc<Protocol>,
    pub workspace: Arc<Workspace>,
    pub documents: Arc<Documents>,
    pub announced: Announced,
}

/// A core that serves its parts on two threads of its own, from [`InProcessCore::serving`] until it
/// is dropped: one answers requests, and one passes on what changes to the links that watch. Any
/// number of links may watch it, one after another or at once.
///
/// Dropping it stops the core, dropping any unsaved edits, and waits for both threads to end. A link
/// still watching it then gives `LinkError::NoCore`.
pub struct InProcessCore {
    parts: Arc<InProcessParts>,
    threads: Vec<JoinHandle<()>>,
}

impl InProcessCore {
    /// Starts to serve `parts`. The core listens before this returns, so a link that then watches
    /// finds the core. With a core already serving the protocol, it gives
    /// `LinkError::AlreadyServing`.
    pub fn serving(parts: InProcessParts) -> Result<InProcessCore, LinkError> {
        let listening = listen(&parts.protocol)?;
        let parts = Arc::new(parts);
        let answering = {
            let parts = Arc::clone(&parts);
            std::thread::spawn(move || {
                // What serving gave matters to no one: the core is stopped either way.
                let _ = serve(&parts.protocol, listening);
            })
        };
        let passing_on = {
            let parts = Arc::clone(&parts);
            std::thread::spawn(move || pass_events_on(&parts))
        };
        Ok(InProcessCore {
            parts,
            threads: vec![answering, passing_on],
        })
    }

    /// The protocol this core serves, for a link to watch.
    pub(super) fn protocol(&self) -> &Protocol {
        &self.parts.protocol
    }
}

impl Drop for InProcessCore {
    fn drop(&mut self) {
        // A core that has stopped already refuses nothing worth reporting.
        let _ = send(&self.parts.protocol, &Request::Stop { discard: true });
        // Nothing else wakes the thread that passes events on.
        self.parts.announced.end();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Passes on what the workspace announces, some events at a time, until the announcements are ended.
/// It takes the three steps of the core's own program, in the same order: the documents follow the
/// changes, the links that watch are told, and the files are settled.
///
/// With `(` typed on one link, every link that watches is told of it, the one that typed after its
/// reply. The program also goes on after a panic, which here ends the thread.
fn pass_events_on(parts: &InProcessParts) {
    while let Some(events) = parts.announced.wait() {
        push(&parts.protocol, follow_changes(&parts.documents, &events));
        for file in files_to_settle(&events) {
            // No answer is a fault: a text that does not parse waits for the next edit, and one that
            // has moved on is announced again.
            let _ = settle(&parts.workspace, file);
        }
    }
}

/// Each file that `events` say was changed or renamed, once. A renamed one is held under its new
/// path only.
fn files_to_settle(events: &[Event]) -> BTreeSet<&FilePath> {
    let files = events.iter().filter_map(|event| match event {
        Event::FileChanged { file, .. } | Event::FileRenamed { to: file, .. } => Some(file),
        _ => None,
    });
    files.collect()
}
