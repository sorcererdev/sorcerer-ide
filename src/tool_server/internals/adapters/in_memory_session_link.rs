//! The in-memory session link: the test double of the session link port of the tool server
//! feature.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use crate::tool_server::internals::domain::link_error::{BridgeEnd, ToolsLinkError};
use crate::tool_server::internals::domain::session_line::{LONGEST_MESSAGE, Reached, SessionLine};
use crate::tool_server::internals::ports::session_link::{
    SessionLines, SessionLink, SessionListener,
};

/// How long a test's client waits for a reply, or for the core to let its session go, before it
/// fails the test. No passing test comes near it.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// A session link that keeps everything in memory, so a test that uses it is fast, deterministic
/// and isolated: it touches no disk, network or clock, and shares nothing with another test.
///
/// A client may connect as soon as `listen` has returned; its lines wait until `serve` takes the
/// connection. The bridge takes its input from the test and keeps its output for it.
#[derive(Default)]
pub struct InMemorySessionLink {
    meeting_point: Arc<MeetingPoint>,
    bridge_input: Mutex<BridgeInput>,
    bridge_output: Mutex<Vec<String>>,
}

#[derive(Default)]
struct BridgeInput {
    lines: Vec<String>,
    then: AfterItsLines,
}

/// What the input of a bridge does once its lines are read.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum AfterItsLines {
    #[default]
    Ends,
    /// Nothing more comes, and the agent has not closed it: the bridge lasts until the core ends it.
    StaysOpen,
}

impl SessionLink for InMemorySessionLink {
    fn listen(&self) -> Result<Box<dyn SessionListener>, ToolsLinkError> {
        let mut core = self.meeting_point.core();
        if !matches!(*core, Core::Absent) {
            return Err(ToolsLinkError::AlreadyServing);
        }
        *core = Core::Listening {
            waiting: VecDeque::new(),
            taken_or_waiting: Vec::new(),
        };
        Ok(Box::new(InMemorySessionListener {
            meeting_point: Arc::clone(&self.meeting_point),
        }))
    }

    /// Sends the test's lines, and then the end of the input unless it stays open, and keeps every reply.
    fn bridge(&self, first_line: Option<&str>) -> Result<BridgeEnd, ToolsLinkError> {
        let session = self.meeting_point.connect().ok_or(ToolsLinkError::NoCore)?;
        let input = locked(&self.bridge_input);
        for line in first_line
            .into_iter()
            .chain(input.lines.iter().map(String::as_str))
        {
            session.send(line);
        }
        if input.then == AfterItsLines::Ends {
            session.end_sending();
        }
        *locked(&self.bridge_output) = std::iter::from_fn(|| session.next_reply()).collect();
        Ok(match input.then {
            AfterItsLines::Ends => BridgeEnd::InputEnded,
            AfterItsLines::StaysOpen => BridgeEnd::CoreClosed,
        })
    }
}

impl InMemorySessionLink {
    /// A new connection to the core. With no core listening, or one that has stopped, it has
    /// ended already.
    pub fn connect(&self) -> TestSession {
        self.meeting_point
            .connect()
            .unwrap_or_else(|| connection().0)
    }

    /// Sets the lines the next `bridge` finds on its input.
    pub fn set_bridge_input(&self, lines: &[&str], then: AfterItsLines) {
        *locked(&self.bridge_input) = BridgeInput {
            lines: lines.iter().map(ToString::to_string).collect(),
            then,
        };
    }

    /// The replies the last `bridge` gave.
    pub fn bridge_output(&self) -> Vec<String> {
        locked(&self.bridge_output).clone()
    }
}

/// Where clients and the core find each other.
#[derive(Default)]
struct MeetingPoint {
    core: Mutex<Core>,
    /// Told when a client connects and when the core stops.
    changed: Condvar,
}

#[derive(Default)]
enum Core {
    /// Nobody listens.
    #[default]
    Absent,
    Listening {
        /// The connections `serve` has not taken yet, the oldest first.
        waiting: VecDeque<InMemorySessionLines>,
        /// A way to each connection made so far, for the end marker of `stop`. It does not keep
        /// the connection open: once the client has dropped its end, there is no way any more.
        taken_or_waiting: Vec<Weak<Sender<Sent>>>,
    },
    /// The core has stopped. No other can listen until its listener is dropped.
    Stopped,
}

impl MeetingPoint {
    fn core(&self) -> MutexGuard<'_, Core> {
        locked(&self.core)
    }

    /// The client's end of a new connection, while a core listens.
    fn connect(&self) -> Option<TestSession> {
        let mut core = self.core();
        let Core::Listening {
            waiting,
            taken_or_waiting,
        } = &mut *core
        else {
            return None;
        };
        let (client, lines) = connection();
        taken_or_waiting.push(Arc::downgrade(&client.lines));
        waiting.push_back(lines);
        self.changed.notify_all();
        Some(client)
    }

    /// The next connection to serve, waiting for one; `None` once the core has stopped.
    fn next_connection(&self) -> Option<InMemorySessionLines> {
        let mut core = self
            .changed
            .wait_while(
                self.core(),
                |core| matches!(core, Core::Listening { waiting, .. } if waiting.is_empty()),
            )
            .unwrap_or_else(PoisonError::into_inner);
        match &mut *core {
            Core::Listening { waiting, .. } => waiting.pop_front(),
            Core::Absent | Core::Stopped => None,
        }
    }
}

/// The core's end of the link. Dropping it lets a core listen again.
struct InMemorySessionListener {
    meeting_point: Arc<MeetingPoint>,
}

impl SessionListener for InMemorySessionListener {
    fn serve(&self, hold: &(dyn Fn(&mut dyn SessionLines) + Sync)) -> Result<(), ToolsLinkError> {
        std::thread::scope(|scope| {
            while let Some(mut lines) = self.meeting_point.next_connection() {
                scope.spawn(move || hold(&mut lines));
            }
        });
        Ok(())
    }

    /// Sends the end marker to every connection, which wakes a session waiting for a line. A
    /// connection `serve` had not taken is dropped unserved.
    fn stop(&self) {
        let before = std::mem::replace(&mut *self.meeting_point.core(), Core::Stopped);
        if let Core::Listening {
            taken_or_waiting, ..
        } = before
        {
            for lines in taken_or_waiting.iter().filter_map(Weak::upgrade) {
                // A session that is over needs no end.
                let _ = lines.send(Sent::End);
            }
        }
        self.meeting_point.changed.notify_all();
    }
}

impl Drop for InMemorySessionListener {
    fn drop(&mut self) {
        *self.meeting_point.core() = Core::Absent;
    }
}

/// What a client puts on its connection.
enum Sent {
    Line(String),
    /// Nothing more will come: the client has ended its side, or the core has stopped.
    End,
}

/// The two ends of a new connection.
fn connection() -> (TestSession, InMemorySessionLines) {
    let (lines, arriving) = channel();
    let (reply_to, replies) = channel();
    let client = TestSession {
        lines: Arc::new(lines),
        replies,
    };
    let core = InMemorySessionLines { arriving, reply_to };
    (client, core)
}

/// The core's end of a connection. Dropping it closes the connection.
struct InMemorySessionLines {
    arriving: Receiver<Sent>,
    reply_to: Sender<String>,
}

impl SessionLines for InMemorySessionLines {
    fn next(&mut self) -> Option<SessionLine> {
        match self.arriving.recv() {
            Ok(Sent::Line(line)) if line.len() > LONGEST_MESSAGE => Some(SessionLine::TooLong),
            Ok(Sent::Line(line)) => Some(SessionLine::Whole(line.into_bytes())),
            // The client ended its side or the core stopped, or the client has gone.
            Ok(Sent::End) | Err(_) => None,
        }
    }

    fn reply(&mut self, line: &str) -> Reached {
        match self.reply_to.send(line.to_string()) {
            Ok(()) => Reached::Client,
            Err(_) => Reached::Nobody,
        }
    }
}

/// An agent's end of one connection, as a test drives it. Dropping it breaks the connection off,
/// as a killed bridge does.
pub struct TestSession {
    lines: Arc<Sender<Sent>>,
    replies: Receiver<String>,
}

impl TestSession {
    /// Sends one line, given without its line end. On a connection that has ended it is lost.
    pub fn send(&self, line: &str) {
        let _ = self.lines.send(Sent::Line(line.to_string()));
    }

    /// The next reply, waiting for it, or `None` when the core has closed the connection. Panics
    /// after 30 seconds, so a core that never answers fails the test rather than hanging it.
    pub fn next_reply(&self) -> Option<String> {
        match self.replies.recv_timeout(LONGEST_WAIT) {
            Ok(reply) => Some(reply),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                panic!("the core neither replied nor closed the connection in {LONGEST_WAIT:?}")
            }
        }
    }

    /// From now on no reply reaches this client, which can still send.
    pub fn stop_reading(&mut self) {
        self.replies = channel().1;
    }

    /// Closes the connection, and returns once the core has let the session go. A core that
    /// listens must be serving, or this panics after 30 seconds, as `next_reply` does.
    pub fn end(self) {
        self.end_sending();
        while self.next_reply().is_some() {}
    }

    fn end_sending(&self) {
        // A connection the core has closed needs no end.
        let _ = self.lines.send(Sent::End);
    }
}

/// A poisoned lock is taken over: a test that panicked has failed already.
fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
