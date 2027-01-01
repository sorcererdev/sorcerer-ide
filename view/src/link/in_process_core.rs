//! A core served in this process, on threads of its own: what an in-process link watches.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread::JoinHandle;

use sorcerer_ide::definitions::commands::{
    end_readings::end_readings, read_the_repository::read_the_repository,
    wait_for_a_reading::wait_for_a_reading,
};
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::commands::follow_changes::follow_changes;

use sorcerer_ide::documents::commands::keep_documents::keep_documents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::protocol::commands::{
    listen::listen, pass_told_on::pass_told_on, push_list_read::push_list_read,
    push_tasks::push_tasks, send::send, serve::serve, tell_the_ends::tell_the_ends,
    tell_to_review::tell_to_review,
};
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{LinkError, Request};
use sorcerer_ide::review::commands::follow_changes::follow_changes as review_the_changes;
use sorcerer_ide::review::commands::keep_review::keep_review;
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::commands::{
    changes_were_followed::changes_were_followed, end_news::end_news,
    stop_every_task::stop_every_task, wait_for_news::wait_for_news,
};
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, Workspace};
use sorcerer_ide::workspace::{Event, FilePath};

/// What a core is served from. The `protocol` is built over the same `workspace`, `documents`, `definitions`, `review` and
/// `tasks`,
/// and `announced` is what that workspace announces.
pub struct InProcessParts {
    pub protocol: Arc<Protocol>,
    pub workspace: Arc<Workspace>,
    pub documents: Arc<Documents>,
    pub definitions: Arc<Definitions>,
    pub review: Arc<Review>,
    pub tasks: Arc<Tasks>,
    pub announced: Announced,
}

/// A core that serves its parts on four threads of its own, from [`InProcessCore::serving`] until it
/// is dropped: one answers requests, one passes on what changes to the links that watch, one tells them of the tasks, and
/// one reads the definitions of the repository. Any
/// number of links may watch it, one after another or at once.
///
/// Dropping it stops the core, dropping any unsaved edits, and every task, and waits for the threads to end. A link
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
        let on_its_own = |work: fn(&InProcessParts)| {
            let parts = Arc::clone(&parts);
            std::thread::spawn(move || work(&parts))
        };
        let threads = vec![
            answering,
            on_its_own(pass_events_on),
            on_its_own(pass_tasks_on),
            on_its_own(read_when_asked),
        ];
        Ok(InProcessCore { parts, threads })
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
        // Nothing else wakes the three threads that pass on and read.
        stop_every_task(&self.parts.tasks);
        end_news(&self.parts.tasks);
        end_readings(&self.parts.definitions);
        self.parts.announced.end();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Passes on what the workspace announces, some events at a time, until the announcements are ended.
/// It takes the steps of the core's own program, in the same order: the documents follow the
/// changes, the links that watch are told, the files are settled, the workspace looks at one file it
/// holds, once the disk was said to have changed, after which the documents are kept. The review follows each
/// change once the links were told of it, and tells them what is to review in its file.
///
/// With `(` typed on one link, every link that watches is told of it, the one that typed after its
/// reply. With two files changed on the disk, the links are told of the first before the second is
/// looked at. The program also goes on after a panic, which here ends the thread.
fn pass_events_on(parts: &InProcessParts) {
    while let Some(heard) = parts.announced.wait() {
        for event in &heard.events {
            follow_changes(&parts.documents, std::slice::from_ref(event));
            pass_told_on(&parts.protocol);
            let files = review_the_changes(&parts.review, std::slice::from_ref(event));
            tell_to_review(&parts.protocol, &files);
            keep_review(&parts.review);
        }
        changes_were_followed(&parts.tasks, parts.announced.taken_up_to());
        settle_the_files_of(parts, &heard.events);
        if heard.disk_changed {
            look_at_one_held_file(parts);
            keep_documents(&parts.documents);
            keep_review(&parts.review);
        }
    }
    // The thread that tells of the tasks may have ended before the last changes were followed.
    tell_the_ends(&parts.protocol);
}

/// Settles each file that `events` changed or renamed, once.
fn settle_the_files_of(parts: &InProcessParts, events: &[Event]) {
    let files_to_settle: BTreeSet<&FilePath> =
        events.iter().filter_map(Event::file_to_settle).collect();
    for file in files_to_settle {
        // No answer is a fault: a text that does not parse waits for the next edit, and one that
        // has moved on is announced again.
        let _ = settle(&parts.workspace, file);
    }
}

/// Has the workspace look at one file it holds, open or set aside, and sees to it that the next
/// turn looks at another if one may wait. A workspace that refuses is closed, and has nothing more to
/// look at.
fn look_at_one_held_file(parts: &InProcessParts) {
    if take_in_from_disk(&parts.workspace) == Ok(MoreWaits::Yes) {
        parts.announced.nudge();
    }
}

/// Tells the links that watch of the tasks, each time that something became of one, until the news ends.
fn pass_tasks_on(parts: &InProcessParts) {
    while wait_for_news(&parts.tasks).is_some() {
        tell_the_ends(&parts.protocol);
        push_tasks(&parts.protocol);
    }
}

/// Reads the definitions of the repository each time that a reading is due, and tells the links that watch what is new,
/// until the readings end.
fn read_when_asked(parts: &InProcessParts) {
    while wait_for_a_reading(&parts.definitions).is_some() {
        // A search says it too when the files cannot be listed.
        let tell = |what| push_list_read(&parts.protocol, what);
        let _ = read_the_repository(&parts.definitions, tell);
    }
}
