//! A link to an in-process core that records what it carries: every request the core sees on it and
//! every message it gives, each in order.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::{LinkError, Message, Push, Request};
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core::InProcessCore;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;

/// How long any one message is awaited: far longer than an answer in memory takes, so it never
/// decides a test that passes.
pub const WAIT: Duration = Duration::from_secs(10);

/// An [`InProcessCoreLink`] that writes down what it carries. The `Watch` the link sends itself is the
/// first request seen.
pub struct RecordingLink {
    link: InProcessCoreLink,
    seen: Mutex<Vec<Request>>,
    given: Mutex<Vec<Message>>,
}

impl RecordingLink {
    /// A link watching `document` on `core`, with the `Watch` already seen.
    pub fn watching(core: &InProcessCore, document: &str) -> Result<RecordingLink, LinkError> {
        let link = InProcessCoreLink::watching(core, document)?;
        let watch = Request::Watch {
            document: document.to_string(),
            progress: true,
        };
        Ok(RecordingLink {
            link,
            seen: Mutex::new(vec![watch]),
            given: Mutex::default(),
        })
    }

    /// Every request the core has seen on this link, the first first, but for the words of where the cursor is. Those ask
    /// for nothing: `cursor_told.rs` tests them.
    pub fn requests_seen(&self) -> Vec<Request> {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let is_a_word = |request: &Request| matches!(request, Request::CursorIn { .. });
        seen.iter()
            .filter(|request| !is_a_word(request))
            .cloned()
            .collect()
    }

    /// Forgets the requests seen so far, so that a test counts only its own.
    pub fn forget_the_requests_seen(&self) {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Every message that was taken off this link, the first first. One that still waits is not
    /// among them.
    pub fn messages_given(&self) -> Vec<Message> {
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The next message. One that does not come fails the test after [`WAIT`], and names the line that waited.
    #[track_caller]
    pub fn next_soon(&self) -> Message {
        self.next(Some(Instant::now() + WAIT))
            .unwrap()
            .expect("no message came in 10 seconds")
    }

    /// Whether a push of change `number`, or of a later one, was given for each of `blocks`.
    pub fn has_told_of_change(&self, number: u64, blocks: &[u64]) -> bool {
        let given = self.messages_given();
        blocks.iter().all(|block| {
            given
                .iter()
                .any(|message| tells_of_change(message, *block, number))
        })
    }

    /// Whether a push was given of what is to review in `file` after change `number`, or after a later one.
    pub fn has_told_what_is_to_review(&self, file: &str, number: u64) -> bool {
        self.messages_given().iter().any(|message| {
            matches!(
                message,
                Message::Push(Push::ToReview { file: of, change, .. }) if of == file && *change >= number
            )
        })
    }

    /// How many pushes were given that say `file` was saved.
    pub fn saves_told_of(&self, file: &str) -> usize {
        self.messages_given()
            .iter()
            .filter(|message| tells_of_a_save(message, file))
            .count()
    }
}

/// Whether `message` is a push that tells `block` of change `number` or of a later one.
fn tells_of_change(message: &Message, block: u64, number: u64) -> bool {
    matches!(
        message,
        Message::Push(Push::BlockChanged { change, .. })
            if change.block == block && change.number >= number
    )
}

fn tells_of_a_save(message: &Message, of: &str) -> bool {
    matches!(message, Message::Push(Push::FileSaved { file, .. }) if file == of)
}

impl CoreLink for RecordingLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.clone());
        self.link.ask(request)
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        let message = self.link.next(until)?;
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(message.clone());
        Ok(message)
    }

    fn close(&self) {
        self.link.close();
    }
}
