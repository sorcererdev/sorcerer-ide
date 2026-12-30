//! The socket session link adapter: the session link port of the tool server feature over the
//! core's socket for tools, as the running core and `sorcerer-ide tools` use it. One connection
//! carries one session, one message on each line; the core holds each in its own thread.

use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use crate::tool_server::internals::domain::link_error::{BridgeEnd, ToolsLinkError};
use crate::tool_server::internals::domain::session_line::{LONGEST_MESSAGE, Reached, SessionLine};
use crate::tool_server::internals::ports::session_link::{
    SessionLines, SessionLink, SessionListener,
};

/// The most the bridge copies at once. It never waits to fill this: it copies what has arrived.
const COPIED_AT_ONCE: usize = 64 * 1024;

/// The real link of the core for one repository, over the core's socket for tools. It holds no
/// feature logic: it carries lines, and `answer_message` decides what each one gets.
pub struct SocketSessionLink {
    sockets: Arc<dyn CoreSockets>,
}

impl SocketSessionLink {
    /// The link over `sockets`. Nothing is opened until `listen` or `bridge` is called.
    pub fn over(sockets: Arc<dyn CoreSockets>) -> SocketSessionLink {
        SocketSessionLink { sockets }
    }
}

impl SessionLink for SocketSessionLink {
    fn listen(&self) -> Result<Box<dyn SessionListener>, ToolsLinkError> {
        let listener = self
            .sockets
            .listen(CoreSocket::Tools)
            .map_err(tools_link_error)?;
        Ok(Box::new(SocketSessionListener { listener }))
    }

    /// Copies standard input to the core on a thread of its own, and the core's replies to
    /// standard output on this one, as they come and without reading them.
    ///
    /// It returns when the connection ends, also while the other thread still waits for input: a
    /// read of standard input cannot be woken, so that thread is not waited for. The process is
    /// expected to exit then, which ends the thread.
    fn bridge(&self, first_line: Option<&str>) -> Result<BridgeEnd, ToolsLinkError> {
        let connection = self
            .sockets
            .connect(CoreSocket::Tools)
            .map_err(tools_link_error)?;
        if let Some(line) = first_line {
            // A core that takes no more has closed the connection, which the first read says.
            let _ = connection.write_all(format!("{line}\n").as_bytes());
        }
        let input_ended = Arc::new(AtomicBool::new(false));
        std::thread::spawn({
            let connection = Arc::clone(&connection);
            let input_ended = Arc::clone(&input_ended);
            move || send_standard_input(&*connection, &input_ended)
        });
        match copy_to_standard_output(&*connection)? {
            RepliesEnd::NobodyReads => Ok(BridgeEnd::InputEnded),
            RepliesEnd::ConnectionEnded if input_ended.load(Ordering::SeqCst) => {
                Ok(BridgeEnd::InputEnded)
            }
            RepliesEnd::ConnectionEnded => Ok(BridgeEnd::CoreClosed),
        }
    }
}

fn tools_link_error(error: CoreSocketsError) -> ToolsLinkError {
    match error {
        CoreSocketsError::NoCore => ToolsLinkError::NoCore,
        CoreSocketsError::AlreadyServing => ToolsLinkError::AlreadyServing,
        CoreSocketsError::NotOnThisSystem => ToolsLinkError::NotOnThisSystem,
        CoreSocketsError::Broken(reason) => ToolsLinkError::Broken(reason),
    }
}

// --- the core's end ---

/// The core's socket for tools, bound.
struct SocketSessionListener {
    listener: Box<dyn Listener>,
}

impl SessionListener for SocketSessionListener {
    fn serve(&self, hold: &(dyn Fn(&mut dyn SessionLines) + Sync)) -> Result<(), ToolsLinkError> {
        self.listener
            .take_connections(&|connection| hold(&mut SocketSessionLines::on(connection)))
            .map_err(tools_link_error)
    }

    fn stop(&self) {
        self.listener.stop();
    }
}

/// The lines on one connection. The reader is kept for as long as the connection, since one read
/// can bring the start of the next line with it.
struct SocketSessionLines<'a> {
    connection: &'a dyn Connection,
    arriving: BufReader<Arriving<'a>>,
}

impl<'a> SocketSessionLines<'a> {
    fn on(connection: &'a dyn Connection) -> SocketSessionLines<'a> {
        SocketSessionLines {
            connection,
            arriving: BufReader::new(Arriving(connection)),
        }
    }
}

impl SessionLines for SocketSessionLines<'_> {
    /// A last line with no line end is given like any other. A message that was cut short is not
    /// valid JSON, so it can only be answered with an error, never done.
    fn next(&mut self) -> Option<SessionLine> {
        let mut line = Vec::new();
        // One byte more than a message may hold: the line end of the longest, or the proof that
        // the line is too long.
        let mut limited = self.arriving.by_ref().take(LONGEST_MESSAGE as u64 + 1);
        match limited.read_until(b'\n', &mut line) {
            // A connection that breaks is an ordinary end of a session too: Claude Code ends its
            // bridge with a signal.
            Ok(0) | Err(_) => None,
            Ok(_) => Some(without_its_line_end(line)),
        }
    }

    fn reply(&mut self, line: &str) -> Reached {
        match self.connection.write_all(format!("{line}\n").as_bytes()) {
            Ok(()) => Reached::Client,
            Err(_) => Reached::Nobody,
        }
    }
}

fn without_its_line_end(mut line: Vec<u8>) -> SessionLine {
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.len() > LONGEST_MESSAGE {
        return SessionLine::TooLong;
    }
    SessionLine::Whole(line)
}

/// Reads from a connection with no deadline: a session may sit idle for hours.
struct Arriving<'a>(&'a dyn Connection);

impl Read for Arriving<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer, None)
    }
}

// --- the agent's end ---

/// Copies standard input to `connection` until the input ends or the core takes no more, and then
/// says that nothing more will be written, so the core answers what it has and closes.
fn send_standard_input(connection: &dyn Connection, input_ended: &AtomicBool) {
    let mut input = io::stdin().lock();
    let mut buffer = vec![0; COPIED_AT_ONCE];
    loop {
        match read_what_arrived(|| input.read(&mut buffer)) {
            // An input that cannot be read has ended too.
            Ok(0) | Err(_) => {
                // Said before the core can hear of it, so the end that follows is known as ours.
                input_ended.store(true, Ordering::SeqCst);
                break;
            }
            Ok(read) => {
                if connection.write_all(&buffer[..read]).is_err() {
                    break;
                }
            }
        }
    }
    connection.end_writing();
}

/// Why no more replies are copied.
enum RepliesEnd {
    ConnectionEnded,
    /// Standard output is closed: the agent has gone.
    NobodyReads,
}

/// Copies what arrives on `connection` to standard output, flushed after each read, since an
/// agent waits for each reply before it goes on.
fn copy_to_standard_output(connection: &dyn Connection) -> Result<RepliesEnd, ToolsLinkError> {
    let mut output = io::stdout().lock();
    let mut buffer = vec![0; COPIED_AT_ONCE];
    loop {
        let read = match read_what_arrived(|| connection.read(&mut buffer, None)) {
            Ok(0) => return Ok(RepliesEnd::ConnectionEnded),
            Ok(read) => read,
            // Linux says so of a connection the core closed with some of our bytes unread.
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                return Ok(RepliesEnd::ConnectionEnded);
            }
            Err(error) => return Err(ToolsLinkError::Broken(error.to_string())),
        };
        let written = output
            .write_all(&buffer[..read])
            .and_then(|()| output.flush());
        match written {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {
                return Ok(RepliesEnd::NobodyReads);
            }
            Err(error) => return Err(ToolsLinkError::Broken(output_text(&error))),
        }
    }
}

/// One read, tried again when a signal cut it short: a bridge that was paused and continued goes
/// on.
fn read_what_arrived(mut read: impl FnMut() -> io::Result<usize>) -> io::Result<usize> {
    loop {
        match read() {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            arrived => return arrived,
        }
    }
}

fn output_text(error: &io::Error) -> String {
    format!("standard output: {error}")
}
