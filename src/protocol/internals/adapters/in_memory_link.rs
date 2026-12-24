//! The in-memory link: the test double of the link port of the protocol feature.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, TryLockError};

use crate::protocol::internals::ports::link::Link;
use crate::protocol::messages::{LinkError, Reply, Request};

/// What a client puts on the line: the request and where to send its reply.
type Call = (Request, Sender<Reply>);

/// A link that keeps everything in memory, so a test that uses it is fast, deterministic and
/// isolated: it touches no disk, network or clock, and shares nothing with another test.
///
/// A client may send as soon as the link exists; the call waits on the line until `serve` takes
/// it. Once `serve` has answered a request that ends serving, the line is closed and `send` gives
/// `NoCore`. With no `serve` ever started, `send` waits for ever, which is why a test that sends
/// starts `serve` first, in another thread.
#[derive(Debug)]
pub struct InMemoryLink {
    line: Mutex<Option<Sender<Call>>>,
    served: Mutex<Receiver<Call>>,
}

impl Default for InMemoryLink {
    fn default() -> Self {
        let (line, served) = channel();
        InMemoryLink {
            line: Mutex::new(Some(line)),
            served: Mutex::new(served),
        }
    }
}

impl Link for InMemoryLink {
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        let served = match self.served.try_lock() {
            Ok(served) => served,
            Err(TryLockError::WouldBlock) => return Err(LinkError::AlreadyServing),
            Err(TryLockError::Poisoned(_)) => return Err(LinkError::Broken("poisoned".into())),
        };
        while let Ok((request, reply_to)) = served.recv() {
            let reply = answer(request);
            let ends_serving = reply.ends_serving();
            if ends_serving {
                self.close_the_line();
            }
            // The client may have given up waiting; there is nobody to tell then.
            let _ = reply_to.send(reply);
            if ends_serving {
                // Calls still waiting get no answer, rather than waiting for ever.
                while served.try_recv().is_ok() {}
                return Ok(());
            }
        }
        Ok(())
    }

    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        let line = self
            .line
            .lock()
            .map_err(|_| LinkError::Broken("poisoned".into()))?
            .clone()
            .ok_or(LinkError::NoCore)?;
        let (reply_to, reply) = channel();
        line.send((request.clone(), reply_to))
            .map_err(|_| LinkError::NoCore)?;
        reply.recv().map_err(|_| LinkError::NoAnswer)
    }
}

impl InMemoryLink {
    fn close_the_line(&self) {
        if let Ok(mut line) = self.line.lock() {
            *line = None;
        }
    }
}
