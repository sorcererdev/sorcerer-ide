//! The connections that watch a document over the core's sockets: whom a push goes to. The link, which
//! is told of a push, and its listener, which serves the connections, share them.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::protocol::internals::adapters::message_queue::MessageQueue;
use crate::protocol::messages::{Push, WhoWatches};

/// The connections open now that watch a document, each with its queue.
#[derive(Debug, Default)]
pub struct Watchers {
    watching: Mutex<Vec<Watcher>>,
}

#[derive(Debug)]
struct Watcher {
    who: WhoWatches,
    queue: Arc<MessageQueue>,
}

impl Watchers {
    /// Puts `push` in the queue of each connection that it is for, and returns.
    pub fn tell(&self, push: &Push) {
        self.locked()
            .iter()
            .filter(|watcher| push.is_for(&watcher.who))
            .for_each(|watcher| watcher.queue.push(push.clone()));
    }

    /// Puts `progress` in the queue of each connection that it is for, and `whole` in that of each other, and returns.
    pub fn tell_progress(&self, progress: &Push, whole: &Push) {
        self.locked().iter().for_each(|watcher| {
            let push = progress.or_instead(whole, &watcher.who);
            watcher.queue.push(push.clone());
        });
    }

    /// Finishes the queue of each connection, and returns. The thread that writes to a connection closes
    /// it once it has written what was in line, and then the connection leaves the watchers.
    pub fn close_all(&self) {
        self.locked()
            .iter()
            .for_each(|watcher| watcher.queue.finish());
    }

    /// Counts a connection among those that watch, until what it gives is dropped. From now on every push that is for it
    /// goes in its queue, behind the first reply.
    pub fn add(&self, who: WhoWatches) -> AmongTheWatchers<'_> {
        let queue = Arc::new(MessageQueue::default());
        self.locked().push(Watcher {
            who,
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
