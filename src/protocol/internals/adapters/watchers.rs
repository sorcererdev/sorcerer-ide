//! The connections that watch a document over the core's sockets: whom a push goes to. The link, which
//! is told of a push, and its listener, which serves the connections, share them.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::protocol::internals::adapters::message_queue::MessageQueue;
use crate::protocol::messages::Push;

/// The connections open now that watch a document, each with its queue.
#[derive(Debug, Default)]
pub struct Watchers {
    watching: Mutex<Vec<Watcher>>,
}

#[derive(Debug)]
struct Watcher {
    document: String,
    queue: Arc<MessageQueue>,
}

impl Watchers {
    /// Puts `push` in the queue of each connection that watches its document, and returns.
    pub fn tell(&self, push: &Push) {
        self.locked()
            .iter()
            .filter(|watcher| watcher.document == push.document())
            .for_each(|watcher| watcher.queue.push(push.clone()));
    }

    /// Finishes the queue of each connection, and returns. The thread that writes to a connection closes
    /// it once it has written what was in line, and then the connection leaves the watchers.
    pub fn close_all(&self) {
        self.locked()
            .iter()
            .for_each(|watcher| watcher.queue.finish());
    }

    /// Counts a connection among those that watch `document`, until what it gives is dropped. From
    /// now on every push about the document goes in its queue, behind the first reply.
    pub fn add(&self, document: &str) -> AmongTheWatchers<'_> {
        let queue = Arc::new(MessageQueue::default());
        self.locked().push(Watcher {
            document: document.to_string(),
            queue: Arc::clone(&queue),
        });
        AmongTheWatchers {
            watchers: self,
            queue,
        }
    }

    fn locked(&self) -> MutexGuard<'_, Vec<Watcher>> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One connection's place among the watchers, and its queue. Dropping it takes the connection out and
/// finishes the queue: what is in line is still written.
#[derive(Debug)]
pub struct AmongTheWatchers<'a> {
    watchers: &'a Watchers,
    pub queue: Arc<MessageQueue>,
}

impl Drop for AmongTheWatchers<'_> {
    fn drop(&mut self) {
        self.watchers
            .locked()
            .retain(|watcher| !Arc::ptr_eq(&watcher.queue, &self.queue));
        self.queue.finish();
    }
}
