//! Pressing keys in a test, written as a mapping spells them, and the desk they are pressed at.

use std::time::Instant;

use sorcerer_ide::protocol::commands::close_watching::close_watching;
use sorcerer_ide::protocol::messages::{Message, Reply, Request, WireRefusal};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::keys::mapping::Mapping;
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;

use super::clipboard::Clipboard;
use super::core::{A_PATH, TestCore, VERSION_A, is_of_the_marks};
use super::documents::{head, put_the_head_at};
use super::recording_link::{RecordingLink, WAIT};

/// The rows of text of a desk's window.
const ROWS: usize = 20;

/// The file that holds a desk's text, when that is not version A.
const TEXT_PATH: &str = "src/text.txt";

/// A view with its core and its link: each key is pressed and the exchange settled after it.
///
/// `Desk::on_version_a().at(1033)` has the cursor on `time` in line 36, in a window of 20 rows. The
/// file is the only block of `main`.
pub struct Desk {
    pub view: View,
    pub link: RecordingLink,
    pub core: TestCore,
    /// What the keys of [`Desk::press`] copy is on it, and what they paste comes from it.
    pub clipboard: Clipboard,
}

impl Desk {
    /// A desk of these, with nothing on its clipboard.
    pub fn of(view: View, link: RecordingLink, core: TestCore) -> Desk {
        Desk {
            view,
            link,
            core,
            clipboard: Clipboard::default(),
        }
    }

    /// A desk with the built-in mapping on version A of `fixed_clock.rs`, at [`A_PATH`].
    pub fn on_version_a() -> Desk {
        Desk::on_text(VERSION_A)
    }

    /// A desk with the built-in mapping on a file that holds `text`. Version A is shown from its own
    /// path, [`A_PATH`], so that an agent finds its functions there to replace. Any other text is in
    /// `src/text.txt`, a file of no language, which is one node.
    pub fn on_text(text: &str) -> Desk {
        Desk::with(built_in("vim").unwrap(), text)
    }

    /// A desk on a file that holds `text`, at the path that [`Desk::on_text`] says, its mapping read
    /// from `toml`, which may name a built-in one as its parent.
    pub fn with_mapping(toml: &str, text: &str) -> Desk {
        Desk::with(mapping_of(toml), text)
    }

    /// The same on `file`, such as `a.yaml`, for what goes by the ending of its name.
    pub fn on_a_file(toml: &str, file: &str, text: &str) -> Desk {
        let core = TestCore::with_version_a();
        core.disk.write(file, text);
        Desk::showing(file, core, mapping_of(toml), ROWS)
    }

    fn with(mapping: Mapping, text: &str) -> Desk {
        let core = TestCore::with_version_a();
        if text == VERSION_A {
            return Desk::showing(A_PATH, core, mapping, ROWS);
        }
        core.disk.write(TEXT_PATH, text);
        Desk::showing(TEXT_PATH, core, mapping, ROWS)
    }

    /// A desk settled on `file` of `core`, with `rows` rows of text. Its link has seen no request yet.
    fn showing(file: &str, core: TestCore, mapping: Mapping, rows: usize) -> Desk {
        Desk::settled(Some(file.to_string()), core, mapping, rows)
    }

    /// A desk whose document has a block of each node of version A that starts with one of
    /// `first_lines`, the first at the top, and no file to show. Of several that start so the outermost is
    /// taken.
    pub fn on_nodes(first_lines: &[&str]) -> Desk {
        Desk::on_nodes_of(VERSION_A, first_lines)
    }

    /// The same with `rust` as the text of the file at [`A_PATH`], in place of version A.
    pub fn on_nodes_of(rust: &str, first_lines: &[&str]) -> Desk {
        let core = TestCore::with_version_a();
        core.disk.write(A_PATH, rust);
        for first_line in first_lines {
            core.add_at_the_bottom(A_PATH, first_line);
        }
        Desk::settled(None, core, built_in("vim").unwrap(), ROWS)
    }

    /// A desk on the whole of the file at [`A_PATH`], with `rust` as its text.
    pub fn on_the_file(rust: &str) -> Desk {
        let core = TestCore::with_version_a();
        core.disk.write(A_PATH, rust);
        Desk::showing(A_PATH, core, built_in("vim").unwrap(), ROWS)
    }

    /// A desk of a window that was opened on `core` with `show`, once its opening is done.
    fn settled(show: Option<String>, core: TestCore, mapping: Mapping, rows: usize) -> Desk {
        let link = core.watching_main();
        let mut view = View::opening(show, Box::new(NoColors), mapping);
        settle(&mut view, &link, WAIT).unwrap();
        link.forget_the_requests_seen();
        view.take(Input::Resize { rows });
        Desk::of(view, link, core)
    }

    /// The desk with the cursor at `byte` of the first block, by moves from its first line.
    pub fn at(mut self, byte: usize) -> Desk {
        put_the_head_at(&mut self.view, byte);
        self
    }

    /// Presses each of `keys` in turn, as [`press`] does, and settles the exchange after each.
    pub fn press(&mut self, keys: &str) {
        for spelling in keys.split(' ') {
            press(&mut self.view, spelling);
            self.settle();
        }
    }

    /// Has the window become active, as it does when a person comes back to it, and settles the exchange.
    /// What the core finds on the disk comes after that, as pushes.
    pub fn become_active(&mut self) {
        self.view.take(Input::BecameActive);
        self.settle();
    }

    /// Gives the view the pushes that have come, up to change `number` of the first block's file: until
    /// each block of that file has been told of it. It waits for one that is still on its way, and for
    /// none that came before, as with a reply.
    ///
    /// A reply cannot be passed over, as messages keep their order: with one held back, let it come
    /// first.
    pub fn take_pushes_up_to(&mut self, number: u64) {
        let blocks = self.blocks_of_the_first_file();
        while !self.link.has_told_of_change(number, &blocks) {
            self.take_the_next_push();
        }
    }

    /// Gives the view the pushes that have come, up to the one that says the first block's file was
    /// saved for the `count`th time since the link was opened: 1 for the first save. A save has no
    /// number of its own. It waits as [`Desk::take_pushes_up_to`] does.
    pub fn take_pushes_up_to_save(&mut self, count: usize) {
        let file = self.view.blocks()[0].file.clone();
        while self.link.saves_told_of(&file) < count {
            self.take_the_next_push();
        }
    }

    /// Gives the view the pushes that come until it has `count` blocks. It waits as
    /// [`Desk::take_pushes_up_to`] does.
    pub fn take_pushes_until_blocks(&mut self, count: usize) {
        while self.view.blocks().len() != count {
            self.take_the_next_push();
        }
    }

    /// Gives the view the pushes that come until it `is_so`. It waits as [`Desk::take_pushes_up_to`] does.
    pub fn take_pushes_until(&mut self, is_so: impl Fn(&View) -> bool) {
        while !is_so(&self.view) {
            self.take_the_next_push();
        }
    }

    fn take_the_next_push(&mut self) {
        match self.link.next_soon() {
            Message::Reply(reply) => panic!("a reply is before the push: {reply:?}"),
            push => self.view.take(Input::FromCore(push)),
        }
    }

    /// The numbers of the blocks of the first block's file, that one included.
    fn blocks_of_the_first_file(&self) -> Vec<u64> {
        let blocks = self.view.blocks();
        blocks
            .iter()
            .filter(|block| block.file == blocks[0].file)
            .map(|block| block.number)
            .collect()
    }

    /// Presses keys and sends what the view asks, without taking a reply. The replies wait on the link
    /// until [`Desk::let_the_reply_come`]. The core does what is asked: for a refusal by hand see
    /// [`Desk::refuse_what_is_asked`].
    pub fn press_with_the_reply_held(&mut self, keys: &str) {
        for spelling in keys.split(' ') {
            self.clipboard.press(&mut self.view, spelling);
            let word = self.view.next_word_of_the_cursor();
            for request in word.into_iter().chain(self.view.next_request()) {
                self.link.ask(&request).unwrap();
            }
        }
    }

    /// Gives the view the reply that was held back, and settles the exchange: what the view asks next is
    /// sent and answered too.
    pub fn let_the_reply_come(&mut self) {
        self.settle();
    }

    /// Has every key answered, and gives the view all that the core tells of what was done to the file at
    /// [`A_PATH`], however long it needs. What the view asks because of that is answered too.
    #[track_caller]
    pub fn take_all_that_is_told(&mut self) {
        self.settle();
        self.core.wait_until_all_is_told_of(A_PATH);
        while let Some(message) = self.link.next(Some(Instant::now())).unwrap() {
            if !is_of_the_marks(&message) {
                self.view.take(Input::FromCore(message));
            }
        }
        self.settle();
    }

    /// Refuses what the view asks now, with `reason` and `text`, and gives the request back. The core
    /// never sees it, so it changes nothing and no reply of its own is left on the link.
    ///
    /// The keys before it are pressed with [`press`], which sends nothing, and so are those that are to
    /// wait behind the request:
    ///
    /// ```text
    /// press(&mut desk.view, "z i q");
    /// desk.refuse_what_is_asked("no_such_block", "no.");
    /// desk.let_the_reply_come();
    /// ```
    ///
    /// The last line settles what the view asks after the refusal.
    pub fn refuse_what_is_asked(&mut self, reason: &str, text: &str) -> Request {
        let request = self.view.next_request().expect("the view asks nothing now");
        let refused = Reply::Refused(WireRefusal {
            reason: reason.to_string(),
            text: text.to_string(),
            now: None,
            files: Vec::new(),
        });
        self.view.take(Input::FromCore(Message::Reply(refused)));
        request
    }

    /// Waits until the core has done all that was asked on the desk's link. Its replies wait there.
    #[track_caller]
    pub fn wait_until_the_core_has_answered(&self) {
        // The core takes one request at a time: with this reply come, it has answered all before it.
        self.core.watching_main().next_soon();
    }

    /// Has the core close the connection, as it does when it could not tell of a change, and tells the
    /// view. What was still in line on the link is lost, a reply that was held back too.
    pub fn lose_the_connection(&mut self) {
        close_watching(&self.core.protocol);
        while let Ok(lost) = self.link.next(Some(Instant::now() + WAIT)) {
            lost.expect("the core did not close the connection in 10 seconds");
        }
        self.view.take(Input::LinkClosed);
    }

    /// Opens another connection to the desk's core, and settles the exchange.
    pub fn connect_again(&mut self) {
        self.link = self.core.watching_main();
        self.view.take(Input::LinkOpened);
        self.settle();
    }

    /// Puts a core that has just started in the place of the desk's. Its disk has version A, and it has no
    /// document yet.
    pub fn start_the_core_again(&mut self) {
        self.core = TestCore::with_version_a();
    }

    /// The text of the first block, as the view has it.
    pub fn text(&self) -> String {
        self.view.blocks()[0].text.clone()
    }

    /// Settles the exchange with the core, and does what the view asks the window for, until it asks neither
    /// for more.
    fn settle(&mut self) {
        loop {
            settle(&mut self.view, &self.link, WAIT).unwrap();
            if !self.clipboard.serve(&mut self.view) {
                return;
            }
        }
    }
}

/// The text, the head and the mode are these, and nothing waits for another key.
pub fn assert_typed(desk: &Desk, text: &str, at: usize, mode: &str) {
    assert_eq!(desk.text(), text);
    assert_eq!(head(&desk.view), at, "{text}");
    assert_eq!(desk.view.context("mode"), Some(mode), "{text}");
    assert_eq!(desk.view.pending_keys(), "", "{text}");
    assert!(desk.view.settled(), "{text}");
}

/// `at` of version A renamed to `at_time`, 5 bytes longer, by an agent.
pub fn agent_renames_at(desk: &Desk) {
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
}

/// Presses each of `keys` in turn. They are in the mapping's spelling with a space between two:
/// `"3 6 G"` presses three keys, and `"ctrl-d"` one.
pub fn press(view: &mut View, keys: &str) {
    for spelling in keys.split(' ') {
        view.take(Input::Key(press_spelled(spelling)));
    }
}

/// A view settled on version A with `rows` rows of text, its mapping read from `toml`. The
/// mapping may name a built-in one as its parent. Its core is gone: a test that edits keeps a [`Desk`].
pub fn view_with_mapping(toml: &str, rows: usize) -> View {
    Desk::showing(A_PATH, TestCore::with_version_a(), mapping_of(toml), rows).view
}

fn mapping_of(toml: &str) -> Mapping {
    read_mapping(toml, &|name| built_in(name)).unwrap()
}

/// The input that a press of `spelling` is, such as `G` or `ctrl-d`.
pub fn key_input(spelling: &str) -> Input {
    Input::Key(press_spelled(spelling))
}

/// The press a keyboard makes for `spelling`. `G` is a press that types `G`, `space` one that
/// types a space, and `ctrl-d` and `escape` type nothing.
fn press_spelled(spelling: &str) -> KeyPress {
    match Key::of_spelling(spelling).unwrap() {
        Key::Typed(typed) => KeyPress {
            name: typed.to_lowercase().to_string(),
            modifiers: Modifiers {
                shift: typed.is_uppercase(),
                ..Modifiers::default()
            },
            typed: Some(typed),
        },
        Key::Named { name, modifiers } => {
            let types_a_space = name == "space" && !modifiers.control && !modifiers.command;
            KeyPress {
                name,
                modifiers,
                typed: types_a_space.then_some(' '),
            }
        }
    }
}
