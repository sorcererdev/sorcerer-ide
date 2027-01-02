//! The in-memory link: the test double of the link port of the protocol feature.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::protocol::internals::adapters::message_queue::{Ended, MessageQueue};
use crate::protocol::internals::ports::link::{Link, OneClient, RequestListener, Watching};
use crate::protocol::messages::{LinkError, Message, Push, Reply, Request, WhoWatches};

/// The number of one connection between a client and the core, different for each connection
/// made on one link.
type ConnectionNumber = u64;

/// What the core takes off the line, one after another.
#[derive(Debug)]
enum Call {
    /// The first request on a new connection, and where the connection's replies go.
    Open {
        connection: ConnectionNumber,
        request: Request,
        replies: CoresEnd,
    },
    /// A later request on a connection, which the core answers while it keeps the connection
    /// open.
    Ask {
        connection: ConnectionNumber,
        request: Request,
    },
    /// The client has closed its connection.
    Close { connection: ConnectionNumber },
    /// Something to tell the connections that watch its document.
    Push(Push),
    /// What agents write, and the whole list for the connections that do not hear that.
    PushProgress { progress: Push, whole: Push },
    /// Every connection that watches a document is to be closed.
    CloseTheWatching,
}

/// A link that keeps everything in memory, so a test that uses it is fast, deterministic and
/// isolated: it touches no disk or network, and shares nothing with another test.
///
/// A client may send as soon as `listen` has returned; the call waits on the line until `serve`
/// takes it. Before that, and once `serve` has answered a request that ends serving, `send` and
/// `watch` give `NoCore`. With `listen` called and no `serve` started, `send` waits for as long as
/// the listener lives, so a test that sends starts `serve` in another thread.
///
/// The core takes one call at a time, in the order they arrive, so a watcher's replies come in
/// the order it asked. A push is a call too: it is told between two requests, and so after the reply to
/// the request that caused it. Waiting for a message until a moment reads the system's steady clock,
/// as any wait with a deadline must; a moment already past, or no deadline, never waits on it.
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

    /// The first message on a new connection is the reply: nothing is told before it.
    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        let connection = self.connect(request)?;
        match connection.messages.next(None) {
            Ok(Some(Message::Reply(reply))) => Ok(reply),
            _ => Err(LinkError::NoAnswer),
        }
    }

    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError> {
        let watch = Request::Watch {
            document: document.to_string(),
            progress: true,
        };
        Ok(Box::new(self.connect(&watch)?))
    }

    fn push(&self, push: &Push) {
        self.call_if_a_core_listens(Call::Push(push.clone()));
    }

    fn push_progress(&self, progress: &Push, whole: &Push) {
        self.call_if_a_core_listens(Call::PushProgress {
            progress: progress.clone(),
            whole: whole.clone(),
        });
    }

    fn close_the_watching(&self) {
        self.call_if_a_core_listens(Call::CloseTheWatching);
    }
}

impl InMemoryLink {
    /// A new connection to the core, with `first` sent on it.
    fn connect(&self, first: &Request) -> Result<InMemoryConnection, LinkError> {
        let calls = self.calls().ok_or(LinkError::NoCore)?;
        let number = self.connections_made.fetch_add(1, Ordering::Relaxed);
        let messages = Arc::new(MessageQueue::default());
        let open = Call::Open {
            connection: number,
            request: first.clone(),
            replies: CoresEnd(Arc::clone(&messages)),
        };
        calls.send(open).map_err(|_| LinkError::NoCore)?;
        Ok(InMemoryConnection {
            number,
            calls,
            messages,
        })
    }

    /// Puts `call` on the line. A core that has stopped has nobody left to tell.
    fn call_if_a_core_listens(&self, call: Call) {
        if let Some(calls) = self.calls() {
            let _ = calls.send(call);
        }
    }

    /// Where to put a call, while a core listens.
    fn calls(&self) -> Option<Sender<Call>> {
        match &*self.line.lock().unwrap_or_else(PoisonError::into_inner) {
            Line::Open(calls) => Some(calls.clone()),
            Line::Closed | Line::Ending => None,
        }
    }
}

/// The client's end of one connection: the line to the core, and the connection's own queue of
/// messages. Dropping it closes the connection.
#[derive(Debug)]
struct InMemoryConnection {
    number: ConnectionNumber,
    calls: Sender<Call>,
    messages: Arc<MessageQueue>,
}

impl Watching for InMemoryConnection {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        if self.messages.takes_no_more() {
            return Err(LinkError::NoCore);
        }
        let ask = Call::Ask {
            connection: self.number,
            request: request.clone(),
        };
        self.calls.send(ask).map_err(|_| LinkError::NoCore)
    }

    /// The next message in the queue. The queue ends when the core closes the connection: that is
    /// `NoCore`.
    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        self.messages.next(until).map_err(|Ended| LinkError::NoCore)
    }

    /// Ends the queue, and tells the core to forget the connection.
    fn close(&self) {
        self.messages.close();
        // A core that has gone needs no telling.
        let _ = self.calls.send(Call::Close {
            connection: self.number,
        });
    }
}

impl Drop for InMemoryConnection {
    fn drop(&mut self) {
        self.close();
    }
}

/// The core's end of one connection. Dropping it closes the connection: the client can still read
/// what was sent, and then gets the end. So a call that nobody takes leaves no client waiting.
#[derive(Debug)]
struct CoresEnd(Arc<MessageQueue>);

impl Drop for CoresEnd {
    fn drop(&mut self) {
        self.0.finish();
    }
}

/// The core's end of the line. Dropping it closes the line, so that a core can listen again.
#[derive(Debug)]
struct InMemoryListener {
    line: Arc<Mutex<Line>>,
    arriving: Mutex<Receiver<Call>>,
}

/// Whether the core goes on after a call.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Serving {
    GoesOn,
    Ends,
}

impl RequestListener for InMemoryListener {
    fn serve<'a>(
        &self,
        meet: &(dyn Fn() -> Box<dyn OneClient + 'a> + Sync),
    ) -> Result<(), LinkError> {
        let arriving = self.arriving.lock().unwrap_or_else(PoisonError::into_inner);
        let mut watchers = KeptOpen::default();
        while let Ok(call) = arriving.recv() {
            if self.take(call, &mut watchers, meet) == Serving::Ends {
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
    /// Does what `call` asks. A request on a connection that the core has closed is dropped.
    fn take<'a>(
        &self,
        call: Call,
        watchers: &mut KeptOpen<'a>,
        meet: &(dyn Fn() -> Box<dyn OneClient + 'a> + Sync),
    ) -> Serving {
        match call {
            Call::Open {
                connection,
                request,
                replies,
            } => {
                let client = meet();
                let reply = client.answer(request.clone());
                let watches = who_watches(&request, &reply);
                let serving = self.send(&replies, reply);
                // One that watches no document is closed after its one reply: its end is dropped here.
                if let Some(who) = watches {
                    let watcher = Watcher {
                        who,
                        replies,
                        client,
                    };
                    watchers.0.insert(connection, watcher);
                }
                serving
            }
            Call::Ask {
                connection,
                request,
            } => match watchers.0.get(&connection) {
                Some(watcher) => self.send(&watcher.replies, watcher.client.answer(request)),
                None => Serving::GoesOn,
            },
            Call::Close { connection } => {
                watchers.0.remove(&connection);
                Serving::GoesOn
            }
            Call::Push(push) => {
                watchers.tell(&push);
                Serving::GoesOn
            }
            Call::PushProgress { progress, whole } => {
                watchers.tell_progress(&progress, &whole);
                Serving::GoesOn
            }
            Call::CloseTheWatching => {
                watchers.close_all();
                Serving::GoesOn
            }
        }
    }

    /// Sends `reply`. One that ends serving closes the line first, so that a client which has read it
    /// finds no core.
    fn send(&self, replies: &CoresEnd, reply: Reply) -> Serving {
        let serving = if reply.ends_serving() {
            self.set_the_line(Line::Ending);
            Serving::Ends
        } else {
            Serving::GoesOn
        };
        replies.0.reply(reply);
        serving
    }

    fn set_the_line(&self, line: Line) {
        *self.line.lock().unwrap_or_else(PoisonError::into_inner) = line;
    }
}

impl Drop for InMemoryListener {
    fn drop(&mut self) {
        self.set_the_line(Line::Closed);
    }
}

/// What a connection said of itself, where `reply` to its first request has it watch: only a `Watch` answered
/// with `Ok` has the connection watch.
fn who_watches(first: &Request, reply: &Reply) -> Option<WhoWatches> {
    match first {
        Request::Watch { document, progress } if reply.keeps_the_connection_open(first) => {
            Some(WhoWatches {
                document: document.clone(),
                progress: *progress,
            })
        }
        _ => None,
    }
}

/// The connections the core keeps open, each with the document it watches. Every other connection is
/// closed after its one reply.
#[derive(Default)]
struct KeptOpen<'a>(HashMap<ConnectionNumber, Watcher<'a>>);

struct Watcher<'a> {
    who: WhoWatches,
    replies: CoresEnd,
    client: Box<dyn OneClient + 'a>,
}

impl<'a> KeptOpen<'a> {
    /// Tells `push` to each connection that it is for. One whose queue that makes too long
    /// is closed.
    fn tell(&mut self, push: &Push) {
        self.0
            .values()
            .filter(|watcher| push.is_for(&watcher.who))
            .for_each(|watcher| watcher.replies.0.push(push.clone()));
        self.close_the_slow();
    }

    /// Tells `progress` to each connection that it is for, and `whole` to each other.
    fn tell_progress(&mut self, progress: &Push, whole: &Push) {
        self.0.values().for_each(|watcher| {
            let push = progress.or_instead(whole, &watcher.who);
            watcher.replies.0.push(push.clone());
        });
        self.close_the_slow();
    }

    fn close_the_slow(&mut self) {
        self.0
            .retain(|_, watcher| !watcher.replies.0.takes_no_more());
    }

    /// Drops the core's end of each connection, which closes it.
    fn close_all(&mut self) {
        self.0.clear();
    }
}
