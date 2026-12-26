//! The core sockets port: the place where the core for one repository listens, and where its
//! clients find it.
//!
//! A core has two sockets, one for each way in, and one lock that says "a core is serving this
//! repository" and covers both. A feature's own adapter uses this port to carry its messages; it
//! decides what the bytes mean, and this port only carries them.

use std::io;
use std::sync::Arc;
use std::time::Instant;

/// One of the two sockets of a core. Both are in one folder, and their files share the first part
/// of their name, 16 hex digits that stand for the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoreSocket {
    /// For a window or the command line: one request on each connection, or a window's that stays
    /// open. Its file ends in `.sock`.
    Requests,
    /// For an agent's session, which keeps its connection for as long as it runs. Its file ends in
    /// `.mcp`, for the protocol spoken there.
    Tools,
}

/// Why a socket could not be listened on or connected to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreSocketsError {
    /// No core is serving this repository.
    NoCore,
    /// A core is already serving this repository, or this one already listens on that socket.
    AlreadyServing,
    /// This system has no such sockets.
    NotOnThisSystem,
    /// The sockets failed, or their folder is not safe to use, with the reason.
    Broken(String),
}

/// The sockets of the core for one repository.
///
/// `main.rs` builds one value and hands it to each feature that is a way in. The first `listen`
/// takes the repository's lock, a second `listen` on the same value shares it, and it is let go
/// when the last listener is dropped. So nobody can listen without the lock, and no two cores
/// serve one repository.
///
/// For example, a core that listens on both its sockets before it says that it is serving:
///
/// ```
/// use sorcerer_ide::platform::ports::core_sockets::{
///     CoreSocket, CoreSockets, CoreSocketsError, Listener,
/// };
///
/// fn listen_on_both(
///     sockets: &dyn CoreSockets,
/// ) -> Result<[Box<dyn Listener>; 2], CoreSocketsError> {
///     Ok([
///         sockets.listen(CoreSocket::Requests)?,
///         sockets.listen(CoreSocket::Tools)?,
///     ])
/// }
/// ```
pub trait CoreSockets: Send + Sync {
    /// Binds `socket`: from then on a client can connect, and its connection waits until
    /// [`Listener::take_connections`] takes it. Dropping the listener ends the listening.
    fn listen(&self, socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError>;

    /// A connection to the core that listens on `socket`. With no such core it gives `NoCore`,
    /// and so does a core that has closed the connection already.
    fn connect(&self, socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError>;
}

/// A socket the core listens on.
pub trait Listener: Send + Sync {
    /// Gives each connection to `serve_one` on its own thread, until `stop`; returns once every
    /// one has finished. A connection is closed when its `serve_one` returns. One for which no
    /// thread can be started is closed unserved, and the others go on.
    ///
    /// It takes connections once: after `stop`, or when called again, it returns `Ok(())` at once.
    fn take_connections(
        &self,
        serve_one: &(dyn Fn(&dyn Connection) + Sync),
    ) -> Result<(), CoreSocketsError>;

    /// Takes no more connections, and ends the reading side of every open one: a thread waiting
    /// in [`Connection::read`] gets `Ok(0)`. A reply being written is still written, for 2 seconds at
    /// most: then every connection left is closed, so a client that does not read holds up nobody.
    /// A `serve_one` that takes longer than that after the stop can write no more. It may be
    /// called from any thread, also before `take_connections`, and more than once. It needs neither
    /// the socket's file nor a free file handle, and does not wait for `take_connections` to
    /// return. A client that connects after it is refused, or reads the end at once.
    fn stop(&self);
}

/// One connection between a client and the core, as either end holds it. One thread may read
/// while another writes.
pub trait Connection: Send + Sync {
    /// Reads what has arrived into `buffer`, waiting for something to arrive, and gives the number
    /// of bytes: `Ok(0)` at the end. Past the moment `until` it gives `ErrorKind::TimedOut`;
    /// `None` waits for ever.
    ///
    /// What the other end wrote before it closed the connection is still read, and then the end.
    fn read(&self, buffer: &mut [u8], until: Option<Instant>) -> io::Result<usize>;

    /// Writes all of `bytes`. Each system write waits at most 30 seconds for the other end to
    /// take it, and then gives `ErrorKind::TimedOut`; a reader that takes a little every 29
    /// seconds can therefore hold the call for longer.
    fn write_all(&self, bytes: &[u8]) -> io::Result<()>;

    /// Says that nothing more will be written: the other end reads the end of the input. This end
    /// can still read.
    fn end_writing(&self);

    /// Closes the connection in both directions at once, from any thread: a `read` that waits gets
    /// the end, and a `write_all` that waits fails, here and at the other end. What was written
    /// before it can still be read there.
    fn close(&self);
}
