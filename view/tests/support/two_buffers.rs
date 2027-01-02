//! A desk with both buffers, the code and the notes, each on its own link to one core.

use std::time::Instant;

use sorcerer_ide::protocol::messages::{Message, Push, WireBlock};
use sorcerer_ide_view::buffers::{Buffer, Buffers};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::view::View;

use super::core::{A_PATH, TestCore};
use super::keys::key_input;
use super::recording_link::{RecordingLink, WAIT};

/// The file that an older core had the notes in. What a test writes there becomes blocks as the notes are opened.
pub const NOTES: &str = ".sorcerer-ide/notes.md";

/// The file of the first block of the notes.
pub const FIRST_NOTE: &str = ".sorcerer-ide/blocks/1.md";

/// The rows of text of the window.
const ROWS: usize = 20;

/// The two buffers of a window, with version A as the code and no notes yet. Each key is pressed and both exchanges are
/// settled after it.
pub struct TwoBuffers {
    pub buffers: Buffers,
    pub code: RecordingLink,
    pub notes: RecordingLink,
    pub core: TestCore,
    /// What was copied last to the system's clipboard.
    pub clipboard: Option<String>,
}

impl TwoBuffers {
    pub fn over_version_a() -> TwoBuffers {
        TwoBuffers::over(TestCore::with_version_a())
    }

    /// The same over `core`, whose disk may have notes already.
    pub fn over(core: TestCore) -> TwoBuffers {
        let code = View::opening(
            Some(A_PATH.to_string()),
            Box::new(NoColors),
            default_mapping(),
        );
        let mut buffers = Buffers::of(code);
        buffers.take_in_the_notes(View::opening_the_notes(
            Box::new(NoColors),
            default_mapping(),
        ));
        let mut two = TwoBuffers {
            buffers,
            code: core.watching_main(),
            notes: RecordingLink::watching(&core.core, "notes").unwrap(),
            core,
            clipboard: None,
        };
        two.buffers.take(Input::Resize { rows: ROWS });
        two.settle();
        two
    }

    /// Presses each of `keys` in turn, and settles both exchanges after each.
    pub fn press(&mut self, keys: &str) {
        for spelling in keys.split(' ') {
            self.buffers.take(key_input(spelling));
            self.settle();
        }
    }

    /// Presses each of `keys` in turn, with nothing sent to the core and nothing heard from it.
    pub fn press_at_once(&mut self, keys: &str) {
        for spelling in keys.split(' ') {
            self.buffers.take(key_input(spelling));
        }
    }

    /// Has every request sent and answered, and serves the clipboard, until neither view wants more.
    pub fn settle(&mut self) {
        loop {
            self.settle_the_link_of(Buffer::Code);
            self.settle_the_link_of(Buffer::Notes);
            let has_served = self.serve_the_window();
            let is_settled =
                [Buffer::Code, Buffer::Notes].map(|buffer| self.buffers.settled(buffer));
            if !has_served && is_settled == [true, true] {
                return;
            }
        }
    }

    /// Sends the next request of the code, if it has one, and takes nothing of what the core says to it yet.
    pub fn send_what_the_code_asks(&mut self) {
        if let Some(request) = self.buffers.next_request(Buffer::Code) {
            self.code.ask(&request).unwrap();
        }
    }

    fn settle_the_link_of(&mut self, buffer: Buffer) {
        while !self.buffers.settled(buffer) {
            if let Some(request) = self.buffers.next_request(buffer) {
                self.link(buffer).ask(&request).unwrap();
            }
            let message = self.link(buffer).next_soon();
            self.buffers.take_for(buffer, Input::FromCore(message));
        }
    }

    fn serve_the_window(&mut self) -> bool {
        let mut has_served = false;
        while let Some((buffer, effect)) = self.buffers.next_effect() {
            has_served = true;
            match effect {
                Effect::ToClipboard(text) => self.clipboard = Some(text),
                Effect::ReadClipboard => {
                    let text = self.clipboard.clone();
                    self.buffers.take_for(buffer, Input::Clipboard(text));
                }
                _ => {}
            }
        }
        has_served
    }

    /// Gives the view of `buffer` the messages that come on its link until it `is_so`, and settles both.
    pub fn take_until(&mut self, buffer: Buffer, is_so: impl Fn(&View) -> bool) {
        while !is_so(self.view(buffer)) {
            let push = self.link(buffer).next_soon();
            assert!(matches!(push, Message::Push(_)), "not a push: {push:?}");
            self.buffers.take_for(buffer, Input::FromCore(push));
            self.settle();
        }
    }

    /// Gives the view of the notes what comes until an answer there has `words`, and until it has heard that no task is at
    /// work any more. The core tells of the tasks after the answer, and a key on a done task needs both.
    pub fn take_the_answer_of_the_task(&mut self, words: &str) {
        self.take_until(Buffer::Notes, some_block_has(words));
        while !self.has_heard_that_the_tasks_are_over() {
            self.notes_take_the_next_message();
        }
    }

    pub fn has_heard_that_the_tasks_are_over(&self) -> bool {
        let given = self.notes.messages_given();
        let mut of_the_tasks = given.iter().rev().filter_map(|message| match message {
            Message::Push(Push::Tasks { working, tasks }) => Some((*working, tasks)),
            _ => None,
        });
        let newest = of_the_tasks.next();
        newest.is_some_and(|(working, tasks)| working == 0 && !tasks.is_empty())
    }

    fn notes_take_the_next_message(&mut self) {
        let message = self.notes.next_soon();
        self.buffers
            .take_for(Buffer::Notes, Input::FromCore(message));
        self.settle();
    }

    /// Gives both views what has come by now.
    pub fn take_what_has_come(&mut self) {
        self.core.wait_until_the_pushes_are_out();
        for buffer in [Buffer::Code, Buffer::Notes] {
            while let Some(message) = self.link(buffer).next(Some(Instant::now())).unwrap() {
                self.buffers.take_for(buffer, Input::FromCore(message));
            }
        }
        self.settle();
    }

    pub fn link(&self, buffer: Buffer) -> &RecordingLink {
        match buffer {
            Buffer::Code => &self.code,
            Buffer::Notes => &self.notes,
        }
    }

    pub fn view(&self, buffer: Buffer) -> &View {
        self.buffers.view_of(buffer).unwrap()
    }

    /// The text of the notes, as their view has it.
    pub fn text_of_the_notes(&self) -> String {
        self.view(Buffer::Notes).blocks()[0].text.clone()
    }

    /// Each block of the notes as 1 where it belongs to a question or a task and 0 where not, what it is, how far, whether it
    /// is closed, and its text, such as `0 question done: why?` and `1 answer closed: It is so.`.
    pub fn listed_in_the_notes(&self) -> Vec<String> {
        let blocks = self.view(Buffer::Notes).blocks().iter();
        blocks.map(in_short).collect()
    }

    /// The context `mode` of the view that is shown.
    pub fn mode(&self) -> Option<&str> {
        self.buffers.view().context("mode")
    }
}

/// How long any message is awaited, for a test that waits by itself.
pub fn until() -> Instant {
    Instant::now() + WAIT
}

/// Whether a block of a view has `text`, as `take_until` asks it.
pub fn some_block_has(text: &str) -> impl Fn(&View) -> bool + '_ {
    move |view| view.blocks().iter().any(|block| block.text.contains(text))
}

fn in_short(block: &WireBlock) -> String {
    let role = block.role.as_ref().unwrap();
    let belongs = usize::from(role.of.is_some());
    let state = role.state.iter().map(|state| format!(" {state}"));
    let state: String = state.collect();
    let closed = if role.closed { " closed" } else { "" };
    let text = block.text.trim_end_matches('\n');
    format!("{belongs} {}{state}{closed}: {text}", role.kind)
}
