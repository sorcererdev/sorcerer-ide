//! The queue of the messages that wait for one client. Both links use it, so that a client gets its
//! replies and pushes in the same order over a socket as in memory.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::protocol::messages::{Message, Push, Reply};

/// The most messages that may wait for a client. One more, and its connection is closed: a client
/// this far behind is better off reading the document again, and the core does not grow for it.
const MOST_WAITING: usize = 10_000;

/// The most bytes that may wait for a client beside the longest message, 64 MiB, or its connection is
/// closed. It bounds what `MOST_WAITING` does not: a client that asks for a long document again and
/// again and reads nothing.
///
/// It is four times the longest request, 16 MiB. The longest text that can be typed at once comes back
/// twice, in the reply and in the push, so two such edits in a row still fit. And 10,000 pushes of
/// 1 KiB fit, so small messages meet the limit on their number first.
const MOST_BYTES_WAITING: usize = 64 * 1024 * 1024;

/// The messages that wait for one client, oldest first. Whoever puts one in never waits.
///
/// Pushes are held back while a request of the client is being answered, and go in after its reply.
/// They are held from the start until the first reply, so a client is told nothing before it. With
/// a request being answered, push 7, the reply to that request and push 8 come out as the reply,
/// push 7, push 8.
#[derive(Debug, Default)]
pub struct MessageQueue {
    messages: Mutex<Messages>,
    /// Told when a message is put in line, and when no more will be.
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Messages {
    in_line: VecDeque<Waiting>,
    /// Pushes made while a request is being answered, oldest first.
    held_back: Vec<Waiting>,
    /// The bytes of all that is in line or held back.
    bytes: usize,
    pushes: Pushes,
    state: State,
}

/// A message that waits, and the bytes of its line.
#[derive(Debug)]
struct Waiting {
    message: Message,
    bytes: usize,
}

/// Where a push goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pushes {
    #[default]
    HeldBack,
    InLine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Open,
    /// Nothing more goes in, and what is in line can still be taken.
    Finished,
    /// Nothing goes in or comes out.
    Closed,
}

/// Every message that was in line has been taken and there will be no more, or the queue was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended;

impl MessageQueue {
    /// Holds pushes back from now until the next reply: a request is about to be answered.
    pub fn hold_pushes(&self) {
        self.locked().pushes = Pushes::HeldBack;
    }

    /// Puts `push` in line, or holds it back until the reply it has to wait for.
    pub fn push(&self, push: Push) {
        let push = Waiting::with(Message::Push(push));
        self.change(|messages| messages.put_push(push));
    }

    /// Puts `reply` in line, and behind it the pushes that were held back for it.
    pub fn reply(&self, reply: Reply) {
        let reply = Waiting::with(Message::Reply(reply));
        self.change(|messages| {
            messages.put_in_line(reply);
            messages.in_line.extend(messages.held_back.drain(..));
            messages.pushes = Pushes::InLine;
        });
    }

    /// Puts `reply` in line as the last message there will be.
    pub fn last_reply(&self, reply: Reply) {
        let reply = Waiting::with(Message::Reply(reply));
        self.change(|messages| {
            messages.put_in_line(reply);
            messages.finish();
        });
    }

    /// Lets nothing more in. What is in line can still be taken, and pushes that
    /// are still held back are dropped.
    pub fn finish(&self) {
        self.change(Messages::finish);
    }

    /// Drops what waits, and takes nothing more.
    pub fn close(&self) {
        self.locked().close();
        self.changed.notify_all();
    }

    /// Whether nothing more goes in: it was finished or closed.
    pub fn takes_no_more(&self) -> bool {
        self.locked().state != State::Open
    }

    /// Takes the next message, waiting for one until the moment `until` at most, or for ever with
    /// `None`. `Ok(None)` when none came by then.
    pub fn next(&self, until: Option<Instant>) -> Result<Option<Message>, Ended> {
        let nothing_yet =
            |messages: &mut Messages| messages.in_line.is_empty() && messages.state == State::Open;
        let waiting = self.locked();
        let mut messages = match until {
            None => self
                .changed
                .wait_while(waiting, nothing_yet)
                .unwrap_or_else(PoisonError::into_inner),
            Some(until) => {
                let left = until.saturating_duration_since(Instant::now());
                let waited = self.changed.wait_timeout_while(waiting, left, nothing_yet);
                waited.unwrap_or_else(PoisonError::into_inner).0
            }
        };
        match messages.take_oldest() {
            None if messages.state != State::Open => Err(Ended),
            next => Ok(next),
        }
    }

    /// Makes `change`, unless nothing more goes in. A queue it makes too long is closed.
    fn change(&self, change: impl FnOnce(&mut Messages)) {
        let mut messages = self.locked();
        if messages.state == State::Open {
            change(&mut messages);
        }
        if messages.are_too_many() {
            messages.close();
        }
        self.changed.notify_all();
    }

    fn locked(&self) -> MutexGuard<'_, Messages> {
        // A poisoned lock is taken over: no code that holds it leaves the queue half changed.
        self.messages.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Messages {
    fn put_in_line(&mut self, message: Waiting) {
        self.bytes += message.bytes;
        self.in_line.push_back(message);
    }

    fn put_push(&mut self, push: Waiting) {
        match self.pushes {
            Pushes::HeldBack => {
                self.bytes += push.bytes;
                self.held_back.push(push);
            }
            Pushes::InLine => self.put_in_line(push),
        }
    }

    fn take_oldest(&mut self) -> Option<Message> {
        let oldest = self.in_line.pop_front()?;
        self.bytes -= oldest.bytes;
        Some(oldest.message)
    }

    /// Whether more waits than may. The bytes of the longest message do not count, so one message of
    /// any length, such as a very long document, reaches a client that reads, whatever waits around it.
    fn are_too_many(&self) -> bool {
        self.in_line.len() + self.held_back.len() > MOST_WAITING
            || self.bytes > MOST_BYTES_WAITING
                && self.bytes - self.bytes_of_the_longest() > MOST_BYTES_WAITING
    }

    fn bytes_of_the_longest(&self) -> usize {
        let waiting = self.in_line.iter().chain(&self.held_back);
        waiting.map(|message| message.bytes).max().unwrap_or(0)
    }

    fn finish(&mut self) {
        let dropped = self.held_back.drain(..).map(|push| push.bytes);
        self.bytes -= dropped.sum::<usize>();
        self.state = State::Finished;
    }

    /// Lets go of the memory too: a client this far behind may stay connected for a while.
    fn close(&mut self) {
        self.in_line = VecDeque::new();
        self.held_back = Vec::new();
        self.bytes = 0;
        self.state = State::Closed;
    }
}

impl Waiting {
    /// `message` with its bytes counted. It is done before the queue is locked, since a document may
    /// be long.
    fn with(message: Message) -> Waiting {
        let mut counted = CountedBytes(0);
        // Counting cannot fail, and a message with no JSON would fail where it is written.
        let _ = serde_json::to_writer(&mut counted, &message);
        Waiting {
            message,
            bytes: counted.0,
        }
    }
}

/// Counts the bytes written to it and keeps none of them.
struct CountedBytes(usize);

impl Write for CountedBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
