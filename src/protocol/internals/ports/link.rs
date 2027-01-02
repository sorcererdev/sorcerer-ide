//! The link port of the protocol feature: carries a request from a client to the running core and
//! the reply back, and what the core tells a client that watches a document.

use std::time::Instant;

use crate::protocol::messages::{LinkError, Message, Push, Reply, Request};

/// The link port: carries a request from a client to the running core and the reply back.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs,
/// `main.rs` fills it with the core's sockets; in tests, with an in-memory link.
///
/// A connection carries one request and its reply, and is closed then, with one exception: a
/// connection whose first request is `Watch`, answered `Ok`, stays open. The core answers its
/// later requests in order, one reply each, with no limit on the time between them, until the
/// client closes it, the core closes all of them ([`Link::close_the_watching`]) or the core stops.
/// A refused `Watch` is closed after its reply, as any other.
///
/// Between the replies on such a connection come the pushes: those about its document, and those that say
/// what is to review in a file, which go to every connection that watches. Each connection has
/// a queue of its own, so one that is slow holds up nobody:
///
/// - A push made while a request of the connection is being answered goes after the reply. So the
///   reply to an edit is read before the push that the edit caused, and pushes keep their order.
/// - The first line is the reply to `Watch`. Every push made after the document in it was read
///   follows, so a client misses none; it may be told of one that the document has already.
/// - A client that does not keep up has its connection closed: when more than 10,000 lines wait for
///   it, or more than 64 MiB beside the longest of them. Over the socket it is also closed, and most
///   often first, when it has taken nothing for 30 seconds while a line waits.
pub trait Link: Send + Sync {
    /// Starts to listen for requests: from then on a client's request reaches this core, and waits
    /// until [`RequestListener::serve`] takes it. With a core listening already it gives
    /// `AlreadyServing`.
    fn listen(&self) -> Result<Box<dyn RequestListener>, LinkError>;

    /// Sends one request to the serving core and waits for its reply. With no core serving it
    /// gives `NoCore`.
    fn send(&self, request: &Request) -> Result<Reply, LinkError>;

    /// Opens a connection that stays open, and sends `Watch { document }` on it, which says that it hears progress. The reply is the
    /// first [`Watching::next`]. With no core serving it gives `NoCore`.
    fn watch(&self, document: &str) -> Result<Box<dyn Watching>, LinkError>;

    /// Tells `push` to every connection open on this core that it is for: `Push::is_for`. It is the
    /// core's end that calls it, on the link it listens on. It returns once the push is on its way to
    /// each queue, and never waits for a client.
    fn push(&self, push: &Push);

    /// Tells `progress` to every connection that it is for, and `whole` in its place to every other one that watches: a
    /// window from before such pushes could not read one. Like `push` it waits for no client.
    fn push_progress(&self, progress: &Push, whole: &Push);

    /// Closes every connection open on this core that watches a document. It is the core's end that
    /// calls it, as with `push`, and like that it never waits for a client. Each client can read what
    /// was in line, and then gets `NoCore`; a `watch` after this opens a new connection.
    fn close_the_watching(&self);
}

/// The client's end of a connection that `watch` opened. Dropping it closes the connection.
pub trait Watching: Send + Sync {
    /// Sends `request` on the connection, without waiting for its reply.
    fn ask(&self, request: &Request) -> Result<(), LinkError>;

    /// The next line from the core: a reply, in the order the requests were sent, or a push between
    /// two of them. `Ok(None)` when none came by `until`; `None` for `until` waits for ever.
    /// `Err(NoCore)` once the core has closed the connection.
    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError>;

    /// Closes the connection from this end, at once and from any thread: a `next` that waits gets
    /// `Err(NoCore)`, an `ask` that waits for the core to read fails, and so does every later one.
    fn close(&self);
}

/// The core's end of the link while it listens. Dropping it ends the listening.
pub trait RequestListener: Send + Sync {
    /// Takes requests and sends back what is answered, until it has answered one whose reply
    /// ends serving. Returns `Ok(())` then, once every connection it took has ended, a watching
    /// one included. Requests of different connections may be answered at the same time, each on a thread of its own.
    ///
    /// `meet` is called once for each connection, and what it gives answers every request of that connection. It is
    /// dropped once the connection has ended, whichever end closed it.
    ///
    /// A client that does not read delays the return by 2 seconds at most.
    fn serve<'a>(
        &self,
        meet: &(dyn Fn() -> Box<dyn OneClient + 'a> + Sync),
    ) -> Result<(), LinkError>;
}

/// What answers the requests of one connection.
pub trait OneClient {
    fn answer(&self, request: Request) -> Reply;
}
