//! The socket link adapter: the link port of the protocol feature over the core's sockets, as the
//! running core uses it. A connection carries one request and its reply, each one JSON object on
//! one line, unless its first request is a `Watch` answered `Ok`: then it stays open, and carries
//! one reply for each later request, in order, and the pushes about its document between them.
//!
//! The core answers each connection in its own thread. One that watches has a second thread, the only
//! one that writes to it, which takes lines from the connection's queue. So nobody else waits for a
//! client that is slow to read: not a push, not another client, and not its own next request.

use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::Builder;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use crate::protocol::internals::adapters::message_queue::MessageQueue;
use crate::protocol::internals::adapters::watchers::Watchers;
use crate::protocol::internals::ports::link::{Link, OneClient, RequestListener, Watching};
use crate::protocol::messages::{
    LinkError, Message, Push, Reply, Request, WhoWatches, WireRefusal,
};

/// How long each end waits for the other's whole line: a client for its reply, the core for the
/// first request on a connection it has taken.
const LINE_WAIT: Duration = Duration::from_secs(30);

/// The most a request line may hold, 16 MiB. A client that sends more with no line end gets the
/// refusal `bad_message`, and its connection is closed.
const LONGEST_REQUEST: u64 = 16 * 1024 * 1024;

/// The real link of the core for one repository, over the core's socket for requests. It holds no
/// feature logic: it carries lines, and `answer` decides what each request gets.
pub struct SocketLink {
    sockets: Arc<dyn CoreSockets>,
    /// Shared with the listener, which puts the connections it serves among them.
    watchers: Arc<Watchers>,
}

impl SocketLink {
    /// The link over `sockets`. Nothing is opened until `listen`, `send` or `watch` is called.
    pub fn over(sockets: Arc<dyn CoreSockets>) -> SocketLink {
        SocketLink {
            sockets,
            watchers: Arc::new(Watchers::default()),
        }
    }
}

impl Link for SocketLink {
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError> {
        let listener = self
            .sockets
            .listen(CoreSocket::Requests)
            .map_err(link_error)?;
        Ok(Box::new(SocketRequestListener {
            listener,
            watchers: Arc::clone(&self.watchers),
        }))
    }

    /// Sends `request` to the core and waits for its reply, at most 30 seconds in all.
    ///
    /// No core to connect to is `NoCore`, and so is a core that closes the connection before the
    /// request is written. No reply in 30 seconds is `NoAnswer`: the time that the writing took counts too, and the
    /// core may still do what was asked. A core that closes the
    /// connection after the request is written, with no reply, is `Broken`: the request may have
    /// been done.
    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        let latest = Instant::now() + LINE_WAIT;
        let connection = self
            .sockets
            .connect(CoreSocket::Requests)
            .map_err(link_error)?;
        write_request(&*connection, request)?;
        read_reply(&*connection, latest)
    }

    /// Connects to the core and writes `Watch { document }`, without waiting for the reply: it is
    /// the first that `next` reads. No core to connect to is `NoCore`.
    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError> {
        let connection = self
            .sockets
            .connect(CoreSocket::Requests)
            .map_err(link_error)?;
        let watch = Request::Watch {
            document: document.to_string(),
            progress: true,
        };
        write_request(&*connection, &watch)?;
        Ok(Box::new(SocketWatching::over(connection)))
    }

    /// Puts `push` in the queues, and writes nothing itself.
    fn push(&self, push: &Push) {
        self.watchers.tell(push);
    }

    fn push_progress(&self, progress: &Push, whole: &Push) {
        self.watchers.tell_progress(progress, whole);
    }

    /// Finishes the queues, and closes no connection itself: each one's writing thread does.
    fn close_the_watching(&self) {
        self.watchers.close_all();
    }
}

fn link_error(error: CoreSocketsError) -> LinkError {
    match error {
        CoreSocketsError::NoCore => LinkError::NoCore,
        CoreSocketsError::AlreadyServing => LinkError::AlreadyServing,
        CoreSocketsError::NotOnThisSystem => LinkError::NotOnThisSystem,
        CoreSocketsError::Broken(reason) => LinkError::Broken(reason),
    }
}

fn write_request(connection: &dyn Connection, request: &Request) -> Result<(), LinkError> {
    write_line(connection, request).map_err(|error| match error.kind() {
        // The core closed the connection before reading: it is stopping, or stopped.
        ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::NotConnected => {
            LinkError::NoCore
        }
        ErrorKind::TimedOut => LinkError::NoAnswer,
        _ => LinkError::Broken(error.to_string()),
    })
}

/// The reply on `connection`, read until the moment `latest` at most.
fn read_reply(connection: &dyn Connection, latest: Instant) -> Result<Reply, LinkError> {
    let mut line = Vec::new();
    let mut reader = BufReader::new(Deadline {
        connection,
        until: Some(latest),
    });
    match reader.read_until(b'\n', &mut line) {
        Ok(0) => Err(LinkError::Broken(closed_without_a_reply_text())),
        Ok(_) => parse_line(&line),
        Err(error) if error.kind() == ErrorKind::TimedOut => Err(LinkError::NoAnswer),
        Err(error) if error.kind() == ErrorKind::ConnectionReset => {
            Err(LinkError::Broken(closed_without_a_reply_text()))
        }
        Err(error) => Err(LinkError::Broken(error.to_string())),
    }
}

/// What the core wrote on one line: a `Reply`, or on a watching connection a `Message`.
fn parse_line<T: DeserializeOwned>(line: &[u8]) -> Result<T, LinkError> {
    serde_json::from_slice(line).map_err(|error| LinkError::Broken(bad_reply_text(&error)))
}

/// The client's end of a connection that `watch` opened. Dropping it closes the connection, and
/// the core's threads for it end.
struct SocketWatching {
    connection: Arc<dyn Connection>,
    messages: Mutex<Messages>,
}

/// The messages arriving on a watching connection. Bytes read past a line end wait in the reader
/// for the next message, and a line that has only partly arrived by a deadline waits in `line`.
struct Messages {
    reader: BufReader<Deadline<Arc<dyn Connection>>>,
    line: Vec<u8>,
}

impl SocketWatching {
    fn over(connection: Arc<dyn Connection>) -> SocketWatching {
        let reader = BufReader::new(Deadline {
            connection: Arc::clone(&connection),
            until: None,
        });
        SocketWatching {
            connection,
            messages: Mutex::new(Messages {
                reader,
                line: Vec::new(),
            }),
        }
    }
}

impl Watching for SocketWatching {
    /// Writes `request` on the connection. A core that has closed it is `NoCore`.
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        write_request(&*self.connection, request)
    }

    /// The next whole line. The end of the connection, or a reset, is `NoCore`: the core has stopped,
    /// refused the watch, or given up on a client that did not read. A line that ends there
    /// unfinished is dropped.
    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        let Messages { reader, line } = &mut *messages;
        reader.get_mut().until = until;
        match reader.read_until(b'\n', line) {
            Ok(_) if line.ends_with(b"\n") => parse_line(&std::mem::take(line)).map(Some),
            Ok(_) => Err(LinkError::NoCore),
            Err(error) if error.kind() == ErrorKind::TimedOut => Ok(None),
            Err(error) if error.kind() == ErrorKind::ConnectionReset => Err(LinkError::NoCore),
            Err(error) => Err(LinkError::Broken(error.to_string())),
        }
    }

    /// Closes the socket and touches nothing else: a `next` that waits holds the lock on `messages`.
    fn close(&self) {
        self.connection.close();
    }
}

/// The core's socket for requests, bound, and the connections on it that watch a document.
struct SocketRequestListener {
    listener: Box<dyn Listener>,
    watchers: Arc<Watchers>,
}

impl RequestListener for SocketRequestListener {
    fn serve<'a>(
        &self,
        meet: &(dyn Fn() -> Box<dyn OneClient + 'a> + Sync),
    ) -> Result<(), LinkError> {
        self.listener
            .take_connections(&|connection| self.answer_connection(connection, &*meet()))
            .map_err(link_error)
    }
}

impl SocketRequestListener {
    /// Answers what comes on `connection`: one request, or when the first is a `Watch`, each request
    /// until the client closes the connection or the core stops, whose `stop` ends the wait for the
    /// next line.
    fn answer_connection(&self, connection: &dyn Connection, client: &dyn OneClient) {
        let mut requests = Requests::on(connection);
        match requests.next() {
            Some(Asked::Request(Request::Watch { document, progress })) => {
                let who = WhoWatches { document, progress };
                self.serve_a_watcher(connection, who, requests, client);
            }
            Some(asked) => self.answer_once(connection, asked, client),
            None => {}
        }
    }

    /// Writes the reply to `asked` on `connection`, and stops the core after a reply that ends
    /// serving.
    fn answer_once(&self, connection: &dyn Connection, asked: Asked, client: &dyn OneClient) {
        let reply = reply_to(asked, client);
        // The client may have given up waiting; there is nobody to tell then.
        let _ = write_line(connection, &reply);
        if reply.ends_serving() {
            self.listener.stop();
        }
    }

    /// Serves a connection whose first request is a `Watch` of `document`, with a thread beside this
    /// one that writes.
    ///
    /// The connection is among the watchers before its `Watch` is answered. So a change that comes
    /// after the document in the reply was read is told, however soon it comes.
    fn serve_a_watcher(
        &self,
        connection: &dyn Connection,
        who: WhoWatches,
        requests: Requests<'_>,
        client: &dyn OneClient,
    ) {
        std::thread::scope(|scope| {
            // Dropped as the requests end, or on a panic, which ends the writing thread too.
            let watcher = self.watchers.add(who.clone());
            let queue = Arc::clone(&watcher.queue);
            let writing = Builder::new().spawn_scoped(scope, move || {
                write_what_waits(connection, &queue);
            });
            // With no thread to be had, the connection is closed unanswered.
            if writing.is_ok() {
                self.answer_a_watcher(&watcher.queue, who, requests, client);
            }
        });
    }

    /// Answers the `Watch` of `document`, and when it is not refused each of `requests` after it, all
    /// into `queue`.
    fn answer_a_watcher(
        &self,
        queue: &MessageQueue,
        who: WhoWatches,
        mut requests: Requests<'_>,
        client: &dyn OneClient,
    ) {
        let watch = Request::Watch {
            document: who.document,
            progress: who.progress,
        };
        let reply = client.answer(watch.clone());
        if !reply.keeps_the_connection_open(&watch) {
            return queue.last_reply(reply);
        }
        queue.reply(reply);
        while let Some(asked) = requests.next() {
            if self.answer_into(queue, asked, client) == After::Close {
                return;
            }
        }
    }

    /// Puts the reply to `asked` in `queue`, with the pushes that come meanwhile behind it, and stops the
    /// core after a reply that ends serving.
    fn answer_into(&self, queue: &MessageQueue, asked: Asked, client: &dyn OneClient) -> After {
        queue.hold_pushes();
        if queue.takes_no_more() {
            // Nobody could be told what the request did, so it is not done.
            return After::Close;
        }
        let the_rest_is_lost = matches!(asked, Asked::TooLong);
        let reply = reply_to(asked, client);
        let ends_serving = reply.ends_serving();
        if !the_rest_is_lost && !ends_serving {
            queue.reply(reply);
            return After::KeepOpen;
        }
        queue.last_reply(reply);
        if ends_serving {
            self.listener.stop();
        }
        After::Close
    }
}

/// Writes each message of `queue` on `connection`, until the queue ends or the client takes no more, and
/// then closes the connection. That ends the wait for the client's next request, too.
///
/// A write waits 30 seconds at most, so a client that has taken nothing for so long while a line
/// waits for it is given up.
fn write_what_waits(connection: &dyn Connection, queue: &MessageQueue) {
    while let Ok(Some(message)) = queue.next(None) {
        if write_line(connection, &message).is_err() {
            break;
        }
    }
    queue.close();
    connection.close();
}

/// What becomes of a watching connection after a reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    /// It is read on.
    KeepOpen,
    /// It is closed, once the reply is written.
    Close,
}

/// The requests a client sends on one connection, read one line at a time. Bytes read past a line
/// end wait in the reader for the next line. The first line must arrive within 30 seconds; a later
/// one, on a watching connection, may take any time.
struct Requests<'a> {
    reader: BufReader<Deadline<&'a dyn Connection>>,
}

/// What a client sent on one line.
enum Asked {
    Request(Request),
    /// A whole line that is not a request, and what is wrong with it.
    NoRequest(String),
    /// 16 MiB with no line end: what follows cannot be told apart from the rest of that line.
    TooLong,
}

impl<'a> Requests<'a> {
    fn on(connection: &'a dyn Connection) -> Requests<'a> {
        Requests {
            reader: BufReader::new(Deadline::after(connection, LINE_WAIT)),
        }
    }

    /// What the next line asks, or `None` when nothing more comes: the client closed the connection,
    /// the core stopped, or the first line took over 30 seconds.
    fn next(&mut self) -> Option<Asked> {
        let mut line = Vec::new();
        // The limit reads through the one reader, so bytes past this line stay in it.
        let mut limited = (&mut self.reader).take(LONGEST_REQUEST);
        let read = limited.read_until(b'\n', &mut line);
        self.reader.get_mut().until = None;
        match read {
            Ok(0) | Err(_) => None,
            Ok(read) if read as u64 == LONGEST_REQUEST && !line.ends_with(b"\n") => {
                Some(Asked::TooLong)
            }
            Ok(_) => Some(
                serde_json::from_slice(&line)
                    .map_or_else(|error| Asked::NoRequest(error.to_string()), Asked::Request),
            ),
        }
    }
}

/// The reply to `asked`. A line that is not a request, or is too long, gets the refusal
/// `bad_message`. After the first of those a watching connection goes on, since the next line starts
/// after its line end; the second closes it. The core goes on serving the others.
fn reply_to(asked: Asked, client: &dyn OneClient) -> Reply {
    match asked {
        Asked::Request(request) => client.answer(request),
        Asked::NoRequest(problem) => bad_message(&problem),
        Asked::TooLong => bad_message(&too_long_request_text()),
    }
}

/// Reads from a connection until a moment: each read waits only for the time left, so a client
/// sending one byte at a time cannot stretch the wait. `None` waits for ever.
struct Deadline<C> {
    connection: C,
    until: Option<Instant>,
}

impl<'a> Deadline<&'a dyn Connection> {
    fn after(connection: &'a dyn Connection, wait: Duration) -> Deadline<&'a dyn Connection> {
        Deadline {
            connection,
            until: Some(Instant::now() + wait),
        }
    }
}

impl<C> Read for Deadline<C>
where
    C: Deref,
    C::Target: Connection,
{
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.connection.read(buffer, self.until)
    }
}

fn bad_message(problem: &str) -> Reply {
    Reply::Refused(WireRefusal {
        reason: "bad_message".to_string(),
        text: format!("The message is not a request: {problem}."),
        now: None,
        files: Vec::new(),
    })
}

/// Writes `message` as one JSON object on one line.
fn write_line(connection: &dyn Connection, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_string(message)?;
    line.push('\n');
    connection.write_all(line.as_bytes())
}

fn too_long_request_text() -> String {
    format!("it has {LONGEST_REQUEST} bytes and no line end, and at most that fit")
}

fn closed_without_a_reply_text() -> String {
    "the core closed the connection without a reply".to_string()
}

fn bad_reply_text(error: &serde_json::Error) -> String {
    format!("the core's reply is not a reply: {error}")
}
