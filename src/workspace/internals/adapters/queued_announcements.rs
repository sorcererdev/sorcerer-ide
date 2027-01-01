//! The queued announcements adapter: the announcements port of the workspace feature, as a queue
//! in memory, when the core runs and in tests.

use std::mem;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::workspace::internals::domain::author::Event;

use crate::workspace::internals::domain::events_announced::EventsAnnounced;
use crate::workspace::internals::ports::announcements::Announcements;

/// The events announced and not yet taken, oldest first. Announcing puts them in the queue and
/// returns: it calls nobody, so a command never waits for whoever listens.
///
/// The other end is [`Announced`](crate::workspace::main::Announced), which takes the events out.
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug, Default)]
pub struct QueuedAnnouncements {
    queue: Mutex<Queue>,
    /// Told when events are put in the queue, and when it ends.
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Queue {
    waiting: Vec<Event>,
    /// How many events were put in, those that were taken since too.
    announced: u64,
    /// Whether the disk was said to have changed since the last `wait`.
    disk_changed: bool,
    /// Whether the listener has ended the queue: nothing more is put in it.
    ended: bool,
}

impl QueuedAnnouncements {
    /// The events that wait now, oldest first, which wait no more. Empty when there are none.
    pub fn take(&self) -> Vec<Event> {
        mem::take(&mut self.queue().waiting)
    }

    /// The events that wait, and whether the disk was said to have changed since the last wait, once there is
    /// either: it blocks until then. `None` when the queue has ended and no event waits.
    pub fn wait(&self) -> Option<(Vec<Event>, bool)> {
        let nothing_to_give =
            |queue: &mut Queue| queue.waiting.is_empty() && !queue.disk_changed && !queue.ended;
        let mut queue = self
            .changed
            .wait_while(self.queue(), nothing_to_give)
            .unwrap_or_else(PoisonError::into_inner);
        let waiting = mem::take(&mut queue.waiting);
        let disk_changed = mem::take(&mut queue.disk_changed);
        (!waiting.is_empty() || (disk_changed && !queue.ended)).then_some((waiting, disk_changed))
    }

    /// How many events were taken until now.
    pub fn taken(&self) -> EventsAnnounced {
        let queue = self.queue();
        EventsAnnounced(queue.announced - queue.waiting.len() as u64)
    }

    /// Tells that the disk may have changed, and wakes `wait`. Once the queue has ended it does
    /// nothing, as announcing does nothing.
    pub fn nudge(&self) {
        let mut queue = self.queue();
        if queue.ended {
            return;
        }
        queue.disk_changed = true;
        self.changed.notify_all();
    }

    /// Ends the queue: what waits can still be taken, and nothing announced later is kept.
    pub fn end(&self) {
        self.queue().ended = true;
        self.changed.notify_all();
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        // A poisoned lock is taken over: no code that holds it leaves the queue half changed.
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Announcements for QueuedAnnouncements {
    fn announce(&self, events: &[Event]) {
        let mut queue = self.queue();
        if queue.ended {
            return;
        }
        queue.waiting.extend_from_slice(events);
        queue.announced += events.len() as u64;
        self.changed.notify_all();
    }

    fn announced(&self) -> EventsAnnounced {
        EventsAnnounced(self.queue().announced)
    }
}
