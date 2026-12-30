//! The `serve_tools` command of the tool server feature: holds each connection as one session
//! until serving is stopped.

use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use crate::agents::commands::close_session::{CloseSessionRequest, close_session};
use crate::agents::commands::open_session::{OpenSessionRequest, open_session};
use crate::agents::{Claimed, Grant};
use crate::tool_server::commands::answer_message::{answer_message, too_long_reply};
use crate::tool_server::internals::domain::session_line::{Reached, SessionLine};
use crate::tool_server::internals::ports::session_link::SessionLines;
use crate::tool_server::main::{SessionListening, ToolServer};
use crate::tool_server::queries::claim_line::{Shown, shown_in};
use crate::tool_server::{Tool, ToolsLinkError};
use crate::workspace::SessionNumber;

/// The `serve_tools` command: takes every connection made to `listening`, which the
/// `listen_for_sessions` command gave, until `stop_serving`; returns `Ok(())` once every session
/// is closed. Each connection is held in a thread of its own:
///
/// 1. Open a session that may call the ten tools.
/// 2. Answer each line it sends, in the order they came, until it sends no more.
/// 3. Close the session, and only then the connection.
///
/// With two agents connected, `sessions` lists 1 and 2; when the first goes, it lists 2.
///
/// A panic while answering one line ends that session, with no reply, and nothing else: the other
/// sessions go on, and a new one can connect. A line over 16 MiB is answered with one error, and
/// ends its session too.
pub fn serve_tools(
    tool_server: &ToolServer,
    listening: &SessionListening,
) -> Result<(), ToolsLinkError> {
    listening
        .0
        .serve(&|lines| hold_a_session(tool_server, lines))
}

fn hold_a_session(tool_server: &ToolServer, lines: &mut dyn SessionLines) {
    let session = OpenSession::with_every_tool(tool_server);
    let mut next = lines.next();
    if next
        .as_ref()
        .is_some_and(|first| session.fails_to_claim(first))
    {
        return;
    }
    while let Some(line) = next {
        if session.answer(line, lines).is_break() {
            return;
        }
        next = lines.next();
    }
}

/// A session for as long as its connection is held. Dropping it closes the session, so it is
/// closed whichever way the holding ends, a panic included.
struct OpenSession<'a> {
    tool_server: &'a ToolServer,
    number: SessionNumber,
}

impl OpenSession<'_> {
    fn with_every_tool(tool_server: &ToolServer) -> OpenSession<'_> {
        let request = OpenSessionRequest {
            may_call: Grant::of(Tool::ALL.map(Tool::name)),
        };
        OpenSession {
            tool_server,
            number: open_session(&tool_server.agents, &request),
        }
    }

    /// Whether `first`, the first line of the connection, shows a ticket that is not good. One that is good makes this
    /// the session of the program that it was given to. The line is a notification, so nothing answers it either way,
    /// and on a later line it does nothing.
    fn fails_to_claim(&self, first: &SessionLine) -> bool {
        let SessionLine::Whole(line) = first else {
            return false;
        };
        let ticket = match shown_in(line) {
            Shown::Nothing => return false,
            Shown::NoTicket => return true,
            Shown::Ticket(ticket) => ticket,
        };
        let session = self.number;
        let request = ClaimSessionRequest { session, ticket };
        claim_session(&self.tool_server.agents, &request) == Claimed::No
    }

    /// Answers one line, and says whether the session goes on.
    fn answer(&self, line: SessionLine, lines: &mut dyn SessionLines) -> ControlFlow<()> {
        match line {
            SessionLine::Whole(message) => match self.reply_or_fault(&message) {
                Ok(Some(reply)) => go_on_if_it_arrived(lines.reply(&reply)),
                Ok(None) => ControlFlow::Continue(()),
                Err(Fault) => ControlFlow::Break(()),
            },
            SessionLine::TooLong => {
                // The session ends whether or not the client hears why.
                let _ = lines.reply(&too_long_reply());
                ControlFlow::Break(())
            }
        }
    }

    fn reply_or_fault(&self, message: &[u8]) -> Result<Option<String>, Fault> {
        // Asserting that unwinding is safe holds for what the workspace and the agents keep in
        // memory: each change is swapped in whole or is one map operation, and a lock a panic
        // poisoned is taken over. It does not hold for the disk: a save that panics may have
        // written its file. The workspace then still lists that file as unsaved, so `status`
        // shows it and `discard` settles it.
        catch_unwind(AssertUnwindSafe(|| {
            answer_message(self.tool_server, self.number, message)
        }))
        .map_err(|_| Fault)
    }
}

impl Drop for OpenSession<'_> {
    fn drop(&mut self) {
        let request = CloseSessionRequest {
            session: self.number,
        };
        close_session(&self.tool_server.agents, &request);
    }
}

/// The core panicked while answering a message.
struct Fault;

fn go_on_if_it_arrived(reached: Reached) -> ControlFlow<()> {
    match reached {
        Reached::Client => ControlFlow::Continue(()),
        Reached::Nobody => ControlFlow::Break(()),
    }
}
