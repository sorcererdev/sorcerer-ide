//! The queue of the messages that wait for one client. Both links use it, so that a client gets its
//! replies and pushes in the same order over a socket as in memory.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::protocol::messages::{Message, Push, Reply};

/// The most messages that may wait for a client. One more, and its connection is closed: a client
/// this far behind is better off reading the document again, and the core does not grow for it.
const MOST_WAITING: usize = 10_000;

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
    in_line: VecDeque<Message>,
    /// Pushes made while a request is being answered, oldest first.
    held_back: Vec<Message>,
    pushes: Pushes,
    state: State,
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
        self.change(|messages| {
            let push = Message::Push(push);
            match messages.pushes {
                Pushes::HeldBack => messages.held_back.push(push),
                Pushes::InLine => messages.in_line.push_back(push),
            }
        });
    }

    /// Puts `reply` in line, and behind it the pushes that were held back for it.
    pub fn reply(&self, reply: Reply) {
        self.change(|messages| {
            messages.in_line.push_back(Message::Reply(reply));
            messages.in_line.extend(messages.held_back.drain(..));
            messages.pushes = Pushes::InLine;
        });
    }

    /// Puts `reply` in line as the last message there will be.
    pub fn last_reply(&self, reply: Reply) {
        self.change(|messages| {
            messages.in_line.push_back(Message::Reply(reply));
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

    pub fn is_closed(&self) -> bool {
        self.locked().state == State::Closed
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
        match messages.in_line.pop_front() {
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
        if messages.in_line.len() + messages.held_back.len() > MOST_WAITING {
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
    fn finish(&mut self) {
        self.held_back.clear();
        self.state = State::Finished;
    }

    /// Lets go of the memory too: a client this far behind may stay connected for a while.
    fn close(&mut self) {
        self.in_line = VecDeque::new();
        self.held_back = Vec::new();
        self.state = State::Closed;
    }
}
