//! The session link port of the tool server feature: carries the lines of each connected session
//! to the core, and the replies back.

use crate::tool_server::internals::domain::link_error::{BridgeEnd, ToolsLinkError};
use crate::tool_server::internals::domain::session_line::{Reached, SessionLine};

/// The session link port: carries the lines of each connected session to the core, and the
/// replies back.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs,
/// `main.rs` fills it with the core's socket for tools; in tests, with an in-memory link.
pub trait SessionLink: Send + Sync {
    /// Starts to listen for sessions: from then on an agent can connect, and its lines wait until
    /// [`SessionListener::serve`] takes them. With a core listening already it gives
    /// `AlreadyServing`.
    fn listen(&self) -> Result<Box<dyn SessionListener>, ToolsLinkError>;

    /// The agent's end: carries this process's input to the running core, and what the core
    /// replies to this process's output, until either side ends. With no core serving it gives
    /// `NoCore`.
    ///
    /// When the input ends, every reply still due is given before it returns: three lines and
    /// then the end of the input give three replies and `InputEnded`.
    ///
    /// `first_line`, which holds no line end, is sent as a line of its own before anything of the input.
    fn bridge(&self, first_line: Option<&str>) -> Result<BridgeEnd, ToolsLinkError>;
}

/// The core's end of the link while it listens. Dropping it ends the listening.
pub trait SessionListener: Send + Sync {
    /// Calls `hold` once for each connection, each on a thread of its own, until `stop`; returns
    /// once every one has finished. The client sees its connection close only after `hold` has
    /// returned. After `stop` it returns `Ok(())` at once.
    ///
    /// `hold` must not panic: that is a fault of the whole listener, not of one session.
    fn serve(&self, hold: &(dyn Fn(&mut dyn SessionLines) + Sync)) -> Result<(), ToolsLinkError>;

    /// Takes no more connections and ends the lines of every open one, so a session waiting in
    /// [`SessionLines::next`] gets `None`. A reply being sent is still sent. It may be called from
    /// any thread, also before `serve`.
    fn stop(&self);
}

/// One session's connection, as the core holds it.
pub trait SessionLines {
    /// The next line, waiting for as long as it takes; `None` once the client has gone or the
    /// listener has stopped.
    fn next(&mut self) -> Option<SessionLine>;

    /// Sends `line`, which holds no line end, as one line.
    fn reply(&mut self, line: &str) -> Reached;
}
