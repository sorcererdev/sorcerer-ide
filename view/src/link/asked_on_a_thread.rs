//! A link whose requests are written on a thread of their own, so that whoever asks never waits for the
//! core to read.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use sorcerer_ide::protocol::messages::{LinkError, Message, Request};

use crate::link::core_link::CoreLink;

/// The link `written`, with a thread that writes what is asked on it, in the order it was asked.
///
/// A write waits for a core that does not read, up to 30 seconds. With 100 KB pasted while the core is
/// held up, `ask` still returns at once, and the window goes on painting.
///
/// The first request that cannot be written closes the link: [`CoreLink::next`] then gives
/// `LinkError::NoCore`, as when the core closes it, and nothing more is written. Closing the link, or
/// dropping it, ends the thread too, idle or in the middle of a write. What waits then is never written: the
/// thread knows no link but its own.
pub struct AskedOnAThread {
    written: Arc<dyn CoreLink>,
    /// `None` once the link is closed from this end. The thread ends when this is gone.
    requests: Mutex<Option<Sender<Request>>>,
}

impl AskedOnAThread {
    pub fn over(written: Arc<dyn CoreLink>) -> AskedOnAThread {
        let (requests, asked) = channel();
        let link = Arc::clone(&written);
        std::thread::spawn(move || write_in_order(&*link, &asked));
        AskedOnAThread {
            written,
            requests: Mutex::new(Some(requests)),
        }
    }
}

/// Writes each request as it is asked, until one fails or nobody can ask any more.
fn write_in_order(link: &dyn CoreLink, asked: &Receiver<Request>) {
    let failed = asked.iter().any(|request| link.ask(&request).is_err());
    if failed {
        link.close();
    }
}

impl CoreLink for AskedOnAThread {
    /// Gives `request` to the thread. `Err(NoCore)` once the link is closed, or a request before this one
    /// could not be written. That this one fails is told by [`CoreLink::next`] alone.
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        let requests = self.requests.lock().unwrap_or_else(PoisonError::into_inner);
        requests
            .as_ref()
            .and_then(|requests| requests.send(request.clone()).ok())
            .ok_or(LinkError::NoCore)
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        self.written.next(until)
    }

    fn close(&self) {
        // The link first, so that the thread writes nothing of what still waits.
        self.written.close();
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

impl Drop for AskedOnAThread {
    /// The thread holds the link too, so that dropping it here would not close it.
    fn drop(&mut self) {
        self.close();
    }
}
