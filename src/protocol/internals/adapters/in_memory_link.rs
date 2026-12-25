//! The in-memory link: the test double of the link port of the protocol feature.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::protocol::internals::ports::link::{Link, RequestListener, Watching};
use crate::protocol::messages::{LinkError, Reply, Request};

/// The number of one connection between a client and the core, different for each connection
/// made on one link.
type ConnectionNumber = u64;

/// What a client puts on the line.
#[derive(Debug)]
enum Call {
    /// The first request on a new connection, and where the connection's replies go.
    Open {
        connection: ConnectionNumber,
        request: Request,
        replies: Sender<Reply>,
    },
    /// A later request on a connection, which the core answers while it keeps the connection
    /// open.
    Ask {
        connection: ConnectionNumber,
        request: Request,
    },
    /// The client has closed its connection.
    Close { connection: ConnectionNumber },
}

/// A link that keeps everything in memory, so a test that uses it is fast, deterministic and
/// isolated: it touches no disk or network, and shares nothing with another test.
///
/// A client may send as soon as `listen` has returned; the call waits on the line until `serve`
/// takes it. Before that, and once `serve` has answered a request that ends serving, `send` and
/// `watch` give `NoCore`. With `listen` called and no `serve` started, `send` waits for as long as
/// the listener lives, so a test that sends starts `serve` in another thread.
///
/// The core answers one call at a time, in the order they arrive, so a watcher's replies come in
/// the order it asked. Waiting for a reply until a moment reads the system's steady clock, as any
/// wait with a deadline must; a moment already past, or no deadline, never waits on it.
#[derive(Debug, Default)]
pub struct InMemoryLink {
    line: Arc<Mutex<Line>>,
    /// How many connections have been made: the number the next one gets.
    connections_made: AtomicU64,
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
        let connection = self.connect(request)?;
        let replies = connection
            .replies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        replies.recv().map_err(|_| LinkError::NoAnswer)
    }

    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError> {
        let watch = Request::Watch {
            document: document.to_string(),
        };
        Ok(Box::new(self.connect(&watch)?))
    }
}

impl InMemoryLink {
    /// A new connection to the core, with `first` sent on it.
    fn connect(&self, first: &Request) -> Result<InMemoryConnection, LinkError> {
        let calls = self.calls().ok_or(LinkError::NoCore)?;
        let number = self.connections_made.fetch_add(1, Ordering::Relaxed);
        let (replies_to, replies) = channel();
        let open = Call::Open {
            connection: number,
            request: first.clone(),
            replies: replies_to,
        };
        calls.send(open).map_err(|_| LinkError::NoCore)?;
        Ok(InMemoryConnection {
            number,
            calls,
            replies: Mutex::new(replies),
        })
    }

    /// Where to put a call, while a core listens.
    fn calls(&self) -> Option<Sender<Call>> {
        match &*self.line.lock().unwrap_or_else(PoisonError::into_inner) {
            Line::Open(calls) => Some(calls.clone()),
            Line::Closed | Line::Ending => None,
        }
    }
}

/// The client's end of one connection: the line to the core, and the connection's own channel
/// for replies. Dropping it closes the connection.
#[derive(Debug)]
struct InMemoryConnection {
    number: ConnectionNumber,
    calls: Sender<Call>,
    replies: Mutex<Receiver<Reply>>,
}

impl Watching for InMemoryConnection {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        let ask = Call::Ask {
            connection: self.number,
            request: request.clone(),
        };
        self.calls.send(ask).map_err(|_| LinkError::NoCore)
    }

    /// The next reply on the channel. Its sender is the core's, so the channel ends when the core
    /// closes the connection: that is `NoCore`.
    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError> {
        let replies = self.replies.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(until) = until else {
            return replies.recv().map(Some).map_err(|_| LinkError::NoCore);
        };
        match replies.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(reply) => Ok(Some(reply)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(LinkError::NoCore),
        }
    }
}

impl Drop for InMemoryConnection {
    fn drop(&mut self) {
        // A core that has gone needs no telling.
        let _ = self.calls.send(Call::Close {
            connection: self.number,
        });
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
        let mut watchers = Watchers::default();
        while let Ok(call) = arriving.recv() {
            let Some(asked) = watchers.request_in(call) else {
                continue;
            };
            let reply = answer(asked.request.clone());
            let ends_serving = reply.ends_serving();
            if ends_serving {
                self.set_the_line(Line::Ending);
            }
            watchers.send(asked, reply);
            if ends_serving {
                // Calls still waiting get no answer, rather than waiting for ever. Dropping the
                // watchers on return closes every connection kept open.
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

/// A request for the core to answer, and where its reply goes.
struct Asked {
    connection: ConnectionNumber,
    request: Request,
    replies: Sender<Reply>,
    place: Place,
}

/// Where a request is on its connection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    First,
    Later,
}

/// The connections the core keeps open, after a `Watch` answered `Ok`, each with where its
/// replies go. Every other connection is closed after its one reply.
#[derive(Default)]
struct Watchers(HashMap<ConnectionNumber, Sender<Reply>>);

impl Watchers {
    /// The request in `call`, or `None` for a call with nothing to answer: a close, or a request
    /// on a connection the core has closed.
    fn request_in(&mut self, call: Call) -> Option<Asked> {
        match call {
            Call::Open {
                connection,
                request,
                replies,
            } => Some(Asked {
                connection,
                request,
                replies,
                place: Place::First,
            }),
            Call::Ask {
                connection,
                request,
            } => self.0.get(&connection).map(|replies| Asked {
                connection,
                request,
                replies: replies.clone(),
                place: Place::Later,
            }),
            Call::Close { connection } => {
                self.0.remove(&connection);
                None
            }
        }
    }

    /// Sends `reply` where `asked` came from. A `Watch` answered `Ok` keeps its connection open; a
    /// connection whose client has gone is closed.
    fn send(&mut self, asked: Asked, reply: Reply) {
        let keeps_open =
            asked.place == Place::First && reply.keeps_the_connection_open(&asked.request);
        if asked.replies.send(reply).is_err() {
            self.0.remove(&asked.connection);
        } else if keeps_open {
            self.0.insert(asked.connection, asked.replies);
        }
    }
}
