//! The socket link adapter: the link port of the protocol feature over the core's sockets, as the
//! running core uses it. One connection carries one request and its reply, each one JSON object
//! on one line; the core answers each connection in its own thread.

use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use crate::protocol::internals::ports::link::{Link, RequestListener};
use crate::protocol::messages::{LinkError, Reply, Request, WireRefusal};

/// How long each end waits for the other's whole line: a client for its reply, the core for the
/// request on a connection it has taken.
const LINE_WAIT: Duration = Duration::from_secs(30);

/// The most a request line may hold, 16 MiB. A client that sends more with no line end gets the
/// refusal `bad_message`.
const LONGEST_REQUEST: u64 = 16 * 1024 * 1024;

/// The real link of the core for one repository, over the core's socket for requests. It holds no
/// feature logic: it carries lines, and `answer` decides what each request gets.
pub struct SocketLink {
    sockets: Arc<dyn CoreSockets>,
}

impl SocketLink {
    /// The link over `sockets`. Nothing is opened until `listen` or `send` is called.
    pub fn over(sockets: Arc<dyn CoreSockets>) -> SocketLink {
        SocketLink { sockets }
    }
}

impl Link for SocketLink {
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError> {
        let listener = self
            .sockets
            .listen(CoreSocket::Requests)
            .map_err(link_error)?;
        Ok(Box::new(SocketRequestListener { listener }))
    }

    /// Sends `request` to the core and waits for its reply, at most 30 seconds in all.
    ///
    /// No core to connect to is `NoCore`, and so is a core that closes the connection before the
    /// request is written. No reply in 30 seconds is `NoAnswer`. A core that closes the
    /// connection after the request is written, with no reply, is `Broken`: the request may have
    /// been done.
    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        let connection = self
            .sockets
            .connect(CoreSocket::Requests)
            .map_err(link_error)?;
        write_request(&*connection, request)?;
        read_reply(&*connection)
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

/// The reply on `connection`, read within 30 seconds in all.
fn read_reply(connection: &dyn Connection) -> Result<Reply, LinkError> {
    let mut line = Vec::new();
    let mut reader = BufReader::new(Deadline::after(connection, LINE_WAIT));
    match reader.read_until(b'\n', &mut line) {
        Ok(0) => Err(LinkError::Broken(closed_without_a_reply_text())),
        Ok(_) => {
            serde_json::from_slice(&line).map_err(|error| LinkError::Broken(bad_reply_text(&error)))
        }
        Err(error) if error.kind() == ErrorKind::TimedOut => Err(LinkError::NoAnswer),
        Err(error) if error.kind() == ErrorKind::ConnectionReset => {
            Err(LinkError::Broken(closed_without_a_reply_text()))
        }
        Err(error) => Err(LinkError::Broken(error.to_string())),
    }
}

/// The core's socket for requests, bound.
struct SocketRequestListener {
    listener: Box<dyn Listener>,
}

impl RequestListener for SocketRequestListener {
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        self.listener
            .take_connections(&|connection| self.answer_one(connection, answer))
            .map_err(link_error)
    }
}

impl SocketRequestListener {
    fn answer_one(&self, connection: &dyn Connection, answer: &(dyn Fn(Request) -> Reply + Sync)) {
        let Some(reply) = reply_to_the_request(connection, answer) else {
            return;
        };
        // The client may have given up waiting; there is nobody to tell then.
        let _ = write_line(connection, &reply);
        if reply.ends_serving() {
            self.listener.stop();
        }
    }
}

/// The reply to the one request on `connection`, or `None` when the client closed it, or
/// sent no whole line in 30 seconds, so there is nobody to reply to. A line that is not a
/// request, or 16 MiB with no line end, gets the refusal `bad_message`.
fn reply_to_the_request(
    connection: &dyn Connection,
    answer: &(dyn Fn(Request) -> Reply + Sync),
) -> Option<Reply> {
    match request_line(connection) {
        Line::Whole(line) => Some(match serde_json::from_slice::<Request>(&line) {
            Ok(request) => answer(request),
            Err(error) => bad_message(&error.to_string()),
        }),
        Line::TooLong => Some(bad_message(&too_long_request_text())),
        Line::Nothing => None,
    }
}

/// What a client sent on a connection.
enum Line {
    Whole(Vec<u8>),
    TooLong,
    Nothing,
}

fn request_line(connection: &dyn Connection) -> Line {
    let mut line = Vec::new();
    let limited = Deadline::after(connection, LINE_WAIT).take(LONGEST_REQUEST);
    match BufReader::new(limited).read_until(b'\n', &mut line) {
        Ok(0) | Err(_) => Line::Nothing,
        Ok(read) if read as u64 == LONGEST_REQUEST && !line.ends_with(b"\n") => Line::TooLong,
        Ok(_) => Line::Whole(line),
    }
}

/// Reads from a connection until a moment fixed when it is made: each read waits only for the
/// time left, so a client sending one byte at a time cannot stretch the wait.
struct Deadline<'a> {
    connection: &'a dyn Connection,
    until: Instant,
}

impl<'a> Deadline<'a> {
    fn after(connection: &'a dyn Connection, wait: Duration) -> Deadline<'a> {
        Deadline {
            connection,
            until: Instant::now() + wait,
        }
    }
}

impl Read for Deadline<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.connection.read(buffer, Some(self.until))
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
