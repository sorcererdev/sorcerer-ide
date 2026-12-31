//! What the core was told of where the cursor is, on the connection that is open.

use sorcerer_ide::protocol::messages::{Reply, Request};

use crate::older_core::is_of_an_unknown_request;

/// The block of the cursor as the core knows it. The core uses it for one thing: no agent takes that block out.
///
/// Nobody waits for its answers. A word is sent only while no other answer is awaited, and the core answers in order, so
/// the next answers are to the words. Each connection begins with a new one of these: the core has been told nothing on it.
#[derive(Debug, Default)]
pub(crate) struct CursorTold {
    last: LastTold,
    unanswered: usize,
    core: TheCore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LastTold {
    #[default]
    Nothing,
    /// The cursor is in this block, or in none.
    Block(Option<u64>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TheCore {
    #[default]
    MayTakeIt,
    /// It is from before the windows told, and has said so.
    IsOlder,
}

impl CursorTold {
    /// The request that tells the core that the cursor in `document` is in `block`, where it was told something else last.
    /// Taking it means it is sent. With the cursor going from block 1 to 2 and on in 2, it is given once.
    pub(crate) fn next_word(&mut self, document: &str, block: Option<u64>) -> Option<Request> {
        let is_new = self.last != LastTold::Block(block);
        if self.core == TheCore::IsOlder || !is_new {
            return None;
        }
        self.last = LastTold::Block(block);
        self.unanswered += 1;
        Some(Request::CursorIn {
            document: document.to_string(),
            block,
        })
    }

    /// Whether the next reply is to a word that was sent.
    pub(crate) fn awaits_an_answer(&self) -> bool {
        self.unanswered > 0
    }

    /// Takes the answer to a word. A person is told of none: they asked for nothing, and it would come at each move. A core
    /// that does not know the request is told nothing more.
    pub(crate) fn take_the_answer(&mut self, reply: &Reply) {
        self.unanswered = self.unanswered.saturating_sub(1);
        if matches!(reply, Reply::Refused(refusal) if is_of_an_unknown_request(refusal)) {
            self.core = TheCore::IsOlder;
        }
    }
}
