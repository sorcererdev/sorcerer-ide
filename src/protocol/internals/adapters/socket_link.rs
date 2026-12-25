//! The socket link adapter: the link port of the protocol feature over the core's sockets, as the
//! running core uses it. A connection carries one request and its reply, each one JSON object on
//! one line, unless its first request is a `Watch` answered `Ok`: then it stays open, and carries
//! one reply for each later request, in order. The core answers each connection in its own thread.

use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use crate::protocol::internals::ports::link::{Link, RequestListener, Watching};
use crate::protocol::messages::{LinkError, Reply, Request, WireRefusal};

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
}

impl SocketLink {
    /// The link over `sockets`. Nothing is opened until `listen`, `send` or `watch` is called.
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

    /// Connects to the core and writes `Watch { document }`, without waiting for the reply: it is
    /// the first that `next` reads. No core to connect to is `NoCore`.
    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError> {
        let connection = self
            .sockets
            .connect(CoreSocket::Requests)
            .map_err(link_error)?;
        let watch = Request::Watch {
            document: document.to_string(),
        };
        write_request(&*connection, &watch)?;
        Ok(Box::new(SocketWatching::over(connection)))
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
        Ok(_) => parse_reply(&line),
        Err(error) if error.kind() == ErrorKind::TimedOut => Err(LinkError::NoAnswer),
        Err(error) if error.kind() == ErrorKind::ConnectionReset => {
            Err(LinkError::Broken(closed_without_a_reply_text()))
        }
        Err(error) => Err(LinkError::Broken(error.to_string())),
    }
}

fn parse_reply(line: &[u8]) -> Result<Reply, LinkError> {
    serde_json::from_slice(line).map_err(|error| LinkError::Broken(bad_reply_text(&error)))
}

/// The client's end of a connection that `watch` opened. Dropping it closes the connection, and
/// the core's thread for it ends.
struct SocketWatching {
    connection: Arc<dyn Connection>,
    replies: Mutex<Replies>,
}

/// The replies arriving on a watching connection. Bytes read past a line end wait in the reader
/// for the next reply, and a line that has only partly arrived by a deadline waits in `line`.
struct Replies {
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
            replies: Mutex::new(Replies {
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

    /// The next whole reply line. The end of the connection, or a reset, is `NoCore`: the core
    /// has stopped or refused the watch. A line that ends there unfinished is dropped.
    fn next(&self, until: Option<Instant>) -> Result<Option<Reply>, LinkError> {
        let mut replies = self.replies.lock().unwrap_or_else(PoisonError::into_inner);
        let Replies { reader, line } = &mut *replies;
        reader.get_mut().until = until;
        match reader.read_until(b'\n', line) {
            Ok(_) if line.ends_with(b"\n") => parse_reply(&std::mem::take(line)).map(Some),
            Ok(_) => Err(LinkError::NoCore),
            Err(error) if error.kind() == ErrorKind::TimedOut => Ok(None),
            Err(error) if error.kind() == ErrorKind::ConnectionReset => Err(LinkError::NoCore),
            Err(error) => Err(LinkError::Broken(error.to_string())),
        }
    }
}

/// The core's socket for requests, bound.
struct SocketRequestListener {
    listener: Box<dyn Listener>,
}

impl RequestListener for SocketRequestListener {
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        self.listener
            .take_connections(&|connection| self.answer_connection(connection, answer))
            .map_err(link_error)
    }
}

impl SocketRequestListener {
    /// Answers each request on `connection` in turn, until nothing more comes or the reply to
    /// one closes it. Most connections carry one request; a watching one goes on until the client
    /// closes it or the core stops, whose `stop` ends the wait for its next line.
    fn answer_connection(
        &self,
        connection: &dyn Connection,
        answer: &(dyn Fn(Request) -> Reply + Sync),
    ) {
        let mut requests = Requests::on(connection);
        while let Some(answered) = requests.answer_next(answer) {
            if self.reply_on(connection, &answered) == After::Close {
                return;
            }
        }
    }

    /// Writes the reply on `connection`, and stops the core after a reply that ends serving. Then,
    /// or when the client has gone, the connection is closed.
    fn reply_on(&self, connection: &dyn Connection, answered: &Answered) -> After {
        // The client may have given up waiting; there is nobody to tell then.
        let written = write_line(connection, &answered.reply);
        if answered.reply.ends_serving() {
            self.listener.stop();
            return After::Close;
        }
        match written {
            Ok(()) => answered.after,
            Err(_) => After::Close,
        }
    }
}

/// A reply to send, and what becomes of the connection after it.
struct Answered {
    reply: Reply,
    after: After,
}

/// What becomes of a connection after a reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    /// It is read on: it is a watching connection.
    KeepOpen,
    /// It is closed.
    Close,
}

/// Where a line is on its connection.
#[derive(Clone, Copy)]
enum Place {
    /// The first line, which must arrive within 30 seconds.
    First,
    /// A later line on a watching connection, which may take any time.
    Later,
}

/// The requests a client sends on one connection, read one line at a time. Bytes read past a line
/// end wait in the reader for the next line.
struct Requests<'a> {
    reader: BufReader<Deadline<&'a dyn Connection>>,
    place: Place,
}

impl<'a> Requests<'a> {
    fn on(connection: &'a dyn Connection) -> Requests<'a> {
        Requests {
            reader: BufReader::new(Deadline::after(connection, LINE_WAIT)),
            place: Place::First,
        }
    }

    /// The reply to the next line, or `None` when nothing more comes: the client closed the
    /// connection, the core stopped, or the first line took over 30 seconds. After the first line,
    /// the wait for each line has no limit.
    fn answer_next(&mut self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Option<Answered> {
        let answered = answer_line(self.next_line(), answer, self.place);
        self.place = Place::Later;
        self.reader.get_mut().until = None;
        answered
    }

    fn next_line(&mut self) -> Line {
        let mut line = Vec::new();
        // The limit reads through the one reader, so bytes past this line stay in it.
        let mut limited = (&mut self.reader).take(LONGEST_REQUEST);
        match limited.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => Line::Nothing,
            Ok(read) if read as u64 == LONGEST_REQUEST && !line.ends_with(b"\n") => Line::TooLong,
            Ok(_) => Line::Whole(line),
        }
    }
}

/// What a client sent on a connection, up to a line end.
enum Line {
    Whole(Vec<u8>),
    TooLong,
    Nothing,
}

/// The reply to `line`, or `None` when there is nobody to reply to.
///
/// A line that is not a request gets the refusal `bad_message`; on a watching connection the
/// connection goes on, since the next line starts after its line end. A line of 16 MiB with no line
/// end gets `bad_message` too, and closes the connection, a watching one included: what follows
/// cannot be told apart from the rest of that line. The core goes on serving the others.
fn answer_line(
    line: Line,
    answer: &(dyn Fn(Request) -> Reply + Sync),
    place: Place,
) -> Option<Answered> {
    match line {
        Line::Whole(line) => Some(match serde_json::from_slice::<Request>(&line) {
            Ok(request) => answer_request(request, answer, place),
            Err(error) => Answered {
                reply: bad_message(&error.to_string()),
                after: after_a_line_that_is_no_request(place),
            },
        }),
        Line::TooLong => Some(Answered {
            reply: bad_message(&too_long_request_text()),
            after: After::Close,
        }),
        Line::Nothing => None,
    }
}

/// The reply to `request`. A first request keeps the connection open only when it is a `Watch`
/// answered `Ok`; a later one, on a watching connection, always does.
fn answer_request(
    request: Request,
    answer: &(dyn Fn(Request) -> Reply + Sync),
    place: Place,
) -> Answered {
    match place {
        Place::First => {
            let reply = answer(request.clone());
            let after = if reply.keeps_the_connection_open(&request) {
                After::KeepOpen
            } else {
                After::Close
            };
            Answered { reply, after }
        }
        Place::Later => Answered {
            reply: answer(request),
            after: After::KeepOpen,
        },
    }
}

fn after_a_line_that_is_no_request(place: Place) -> After {
    match place {
        Place::First => After::Close,
        Place::Later => After::KeepOpen,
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
