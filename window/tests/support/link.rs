//! A link to the core whose messages the test itself brings to the window.

use std::sync::Mutex;
use std::time::Instant;

use async_channel::Sender;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{LinkError, Message, Push, Request};

use super::core::WAIT;

/// What a link does with a request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// The reply is there for the window before `ask` returns.
    AtOnce,
    /// The core has the request, and the window gets the reply when the test brings it.
    WhenBrought,
    /// The request fails, as on a connection that is closing.
    Never,
}

/// A link to the core that no thread reads: the test itself brings the messages to the window, so that it
/// decides when each comes. It records what is asked on it.
pub struct TestLink {
    link: InProcessCoreLink,
    pub messages: Sender<FromTheLink>,
    answers: Mutex<Answers>,
    asked: Mutex<Vec<Request>>,
}

impl TestLink {
    pub fn of(link: InProcessCoreLink, messages: Sender<FromTheLink>) -> TestLink {
        TestLink {
            link,
            messages,
            answers: Mutex::new(Answers::AtOnce),
            asked: Mutex::default(),
        }
    }

    pub fn answers(&self, answers: Answers) {
        *self.answers.lock().unwrap() = answers;
    }

    /// The window is told this, as the reading thread would tell it.
    pub fn tell(&self, told: FromTheLink) {
        self.messages.try_send(told).expect("the window is there");
    }

    /// Brings the messages up to the next reply, with the pushes before it.
    pub fn bring_the_reply(&self) {
        while !self.bring_a_message() {}
    }

    /// Brings one message, and says whether it is a reply.
    pub fn bring_a_message(&self) -> bool {
        self.bring_one_that_is(|message| matches!(message, Message::Reply(_)))
    }

    /// Brings the messages up to the next change of a block. What is to review after the change before it may be
    /// among them.
    pub fn bring_the_next_change(&self) {
        let is_a_change =
            |message: &Message| matches!(message, Message::Push(Push::BlockChanged { .. }));
        while !self.bring_one_that_is(is_a_change) {}
    }

    /// Brings one message, and says whether it is what `is_it` looks for.
    fn bring_one_that_is(&self, is_it: impl Fn(&Message) -> bool) -> bool {
        let until = Some(Instant::now() + WAIT);
        let message = self.link.next(until).unwrap().expect("a message comes");
        let found = is_it(&message);
        self.tell(FromTheLink::Message(Box::new(message)));
        found
    }

    /// The text of each edit asked for on this link.
    pub fn texts_typed(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter_map(|request| match request {
                Request::TypeInBlocks { edits, .. } => Some(edits),
                _ => None,
            })
            .map(|edits| edits.iter().map(|edit| edit.text.as_str()).collect())
            .collect()
    }

    /// How often the document was read again.
    pub fn readings(&self) -> usize {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|request| matches!(request, Request::DocumentText { .. }))
            .count()
    }

    /// How often the core was asked to look at the disk.
    pub fn looks(&self) -> usize {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|request| matches!(request, Request::LookAtTheDisk))
            .count()
    }

    /// How many edits were asked for before the core was told, for the first time, which block the cursor is in. `None` where
    /// it was not told.
    pub fn edits_before_the_word_of_the_cursor(&self) -> Option<usize> {
        let asked = self.asked.lock().unwrap();
        let word = asked
            .iter()
            .position(|request| matches!(request, Request::CursorIn { .. }))?;
        let is_an_edit = |request: &&Request| matches!(request, Request::TypeInBlocks { .. });
        Some(asked[..word].iter().filter(is_an_edit).count())
    }
}

impl CoreLink for TestLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        let answers = *self.answers.lock().unwrap();
        if answers == Answers::Never {
            return Err(LinkError::NoCore);
        }
        self.asked.lock().unwrap().push(request.clone());
        self.link.ask(request)?;
        if answers == Answers::AtOnce {
            self.bring_the_reply();
        }
        Ok(())
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        self.link.next(until)
    }

    fn close(&self) {
        self.link.close();
    }
}
