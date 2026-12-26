//! Pressing keys in a test, written as a mapping spells them, and the desk they are pressed at.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::{Message, Push};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::keys::mapping::Mapping;
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;

use super::core::{A_PATH, TestCore, VERSION_A};
use super::documents::put_the_head_at;
use super::recording_link::RecordingLink;

/// How long any one message is awaited: far longer than an answer in memory takes, so it never
/// decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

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
}

impl Desk {
    /// A desk with the built-in mapping on version A of `fixed_clock.rs`, at [`A_PATH`].
    pub fn on_version_a() -> Desk {
        Desk::on_text(VERSION_A)
    }

    /// A desk with the built-in mapping on a file that holds `text`.
    pub fn on_text(text: &str) -> Desk {
        Desk::with(built_in("vim").unwrap(), text)
    }

    /// A desk on a file that holds `text`, its mapping read from `toml`, which may name a built-in
    /// one as its parent.
    pub fn with_mapping(toml: &str, text: &str) -> Desk {
        Desk::with(mapping_of(toml), text)
    }

    /// Version A is shown from its own path, so that its functions are nodes for an agent to
    /// replace. Any other text is a file of no language, and one node.
    fn with(mapping: Mapping, text: &str) -> Desk {
        let core = TestCore::with_version_a();
        if text == VERSION_A {
            return Desk::showing(A_PATH, core, mapping, ROWS);
        }
        core.disk.write(TEXT_PATH, text);
        Desk::showing(TEXT_PATH, core, mapping, ROWS)
    }

    /// A desk settled on `file` of `core`, with `rows` rows of text.
    fn showing(file: &str, core: TestCore, mapping: Mapping, rows: usize) -> Desk {
        let link = core.watching_main();
        let mut view = View::opening(Some(file.to_string()), Box::new(NoColours), mapping);
        settle(&mut view, &link, WAIT).unwrap();
        view.take(Input::Resize { rows });
        Desk { view, link, core }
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

    /// Gives the view the pushes that have come, up to change `number` of the first block's file: until
    /// each block of that file has been told of it. It waits for one that is still on its way, and for
    /// none that came before, as with a reply.
    ///
    /// A reply cannot be passed over, as messages keep their order: with one held back, let it come
    /// first.
    pub fn take_pushes_up_to(&mut self, number: u64) {
        while !self.was_told_of(number) {
            let message = self.link.next(Some(Instant::now() + WAIT)).unwrap();
            let push = match message {
                Some(push @ Message::Push(_)) => push,
                Some(Message::Reply(reply)) => panic!("a reply is before the push: {reply:?}"),
                None => panic!("no push of change {number} came"),
            };
            self.view.take(Input::FromCore(push));
        }
    }

    /// Whether a push of change `number`, or of a later one, was given for each block of the first
    /// block's file.
    fn was_told_of(&self, number: u64) -> bool {
        let given = self.link.messages_given();
        let blocks = self.view.blocks();
        blocks
            .iter()
            .filter(|block| block.file == blocks[0].file)
            .all(|block| {
                given
                    .iter()
                    .any(|message| tells_of(message, block.number, number))
            })
    }

    /// Presses keys and sends what the view asks, without taking a reply. The replies wait on the link
    /// until [`Desk::let_the_reply_come`].
    pub fn press_with_the_reply_held(&mut self, keys: &str) {
        for spelling in keys.split(' ') {
            press(&mut self.view, spelling);
            if let Some(request) = self.view.next_request() {
                self.link.ask(&request).unwrap();
            }
        }
    }

    /// Gives the view the reply that was held back, and settles the exchange: what the view asks next is
    /// sent and answered too.
    pub fn let_the_reply_come(&mut self) {
        self.settle();
    }

    /// The text of the first block, as the view has it.
    pub fn text(&self) -> String {
        self.view.blocks()[0].text.clone()
    }

    fn settle(&mut self) {
        settle(&mut self.view, &self.link, WAIT).unwrap();
    }
}

/// Whether `message` is a push that tells `block` of change `number` or of a later one.
fn tells_of(message: &Message, block: u64, number: u64) -> bool {
    matches!(
        message,
        Message::Push(Push::BlockChanged { change, .. })
            if change.block == block && change.number >= number
    )
}

/// Presses each of `keys` in turn. They are in the mapping's spelling with a space between two:
/// `"3 6 G"` presses three keys, and `"ctrl-d"` one.
pub fn press(view: &mut View, keys: &str) {
    for spelling in keys.split(' ') {
        view.take(Input::Key(press_spelt(spelling)));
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

/// The press a keyboard makes for `spelling`. `G` is a press that types `G`, `space` one that
/// types a space, and `ctrl-d` and `escape` type nothing.
fn press_spelt(spelling: &str) -> KeyPress {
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
