//! The in-memory link: the test double of the link port of the protocol feature.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use crate::protocol::internals::ports::link::{Link, RequestListener};
use crate::protocol::messages::{LinkError, Reply, Request};

/// What a client puts on the line: the request and where to send its reply.
type Call = (Request, Sender<Reply>);

/// A link that keeps everything in memory, so a test that uses it is fast, deterministic and
/// isolated: it touches no disk, network or clock, and shares nothing with another test.
///
/// A client may send as soon as `listen` has returned; the call waits on the line until `serve`
/// takes it. Before that, and once `serve` has answered a request that ends serving, `send` gives
/// `NoCore`. With `listen` called and no `serve` started, `send` waits for as long as the listener
/// lives, so a test that sends starts `serve` in another thread.
#[derive(Debug, Default)]
pub struct InMemoryLink {
    line: Arc<Mutex<Line>>,
}

/// The line between the clients and the core.
#[derive(Debug, Default)]
enum Line {
    /// Nobody listens.
    #[default]
    Closed,
    /// A core listens, and calls reach it.
    Open(Sender<Call>),
    /// The core has answered the request that ends serving. It takes no more calls, but no other
    /// core can listen until its listener is dropped.
    Ending,
}

impl Link for InMemoryLink {
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError> {
        let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(*line, Line::Closed) {
            return Err(LinkError::AlreadyServing);
        }
        let (calls, arriving) = channel();
        *line = Line::Open(calls);
        Ok(Box::new(InMemoryListener {
            line: Arc::clone(&self.line),
            arriving: Mutex::new(arriving),
        }))
    }

    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        let calls = self.calls().ok_or(LinkError::NoCore)?;
        let (reply_to, reply) = channel();
        calls
            .send((request.clone(), reply_to))
            .map_err(|_| LinkError::NoCore)?;
        reply.recv().map_err(|_| LinkError::NoAnswer)
    }
}

impl InMemoryLink {
    /// Where to put a call, while a core listens.
    fn calls(&self) -> Option<Sender<Call>> {
        match &*self.line.lock().unwrap_or_else(PoisonError::into_inner) {
            Line::Open(calls) => Some(calls.clone()),
            Line::Closed | Line::Ending => None,
        }
    }
}

/// The core's end of the line. Dropping it closes the line, so that a core can listen again.
#[derive(Debug)]
struct InMemoryListener {
    line: Arc<Mutex<Line>>,
    arriving: Mutex<Receiver<Call>>,
}

impl RequestListener for InMemoryListener {
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        let arriving = self.arriving.lock().unwrap_or_else(PoisonError::into_inner);
        while let Ok((request, reply_to)) = arriving.recv() {
            let reply = answer(request);
            let ends_serving = reply.ends_serving();
            if ends_serving {
                self.set_the_line(Line::Ending);
            }
            // The client may have given up waiting; there is nobody to tell then.
            let _ = reply_to.send(reply);
            if ends_serving {
                // Calls still waiting get no answer, rather than waiting for ever.
                while arriving.try_recv().is_ok() {}
                return Ok(());
            }
        }
        Ok(())
    }
}

impl InMemoryListener {
    fn set_the_line(&self, line: Line) {
        *self.line.lock().unwrap_or_else(PoisonError::into_inner) = line;
    }
}

impl Drop for InMemoryListener {
    fn drop(&mut self) {
        self.set_the_line(Line::Closed);
    }
}
