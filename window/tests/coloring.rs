//! The thread that colors long blocks: what it colors, in which order it answers, and when it ends. But for
//! the last test there is no window: the test asks, and waits for the answers on the channel.
#![cfg(target_os = "macos")]

mod support;

use std::sync::mpsc;

use async_channel::Sender;
use gpui::TestAppContext;
use sorcerer_ide_view::color::colors::{Color, Colors, Span};
use sorcerer_ide_view::effect::ColorsOwed;
use sorcerer_ide_view::input::Colored;
use sorcerer_ide_window::coloring::{Coloring, color_on_a_thread};
use support::{A_PATH, TestCore, WAIT, next_answer, window_colored_by};

/// The text that [`ColorsInTurn`] panics on.
const FAULTY: &str = "faulty";

/// Three blocks are asked for while the first text is being colored, one of them twice, and one of them
/// again while another is being colored.
#[test]
fn only_the_newest_owed_of_each_block_is_colored_in_the_order_asked() {
    let (thread, (asks, answers)) = thread_in_turn();

    ask(&asks, 1, "a1");
    assert_eq!(thread.begins(), "a1");
    for (block, text) in [(1, "a2"), (2, "b1"), (3, "c1"), (1, "a3")] {
        ask(&asks, block, text);
    }
    thread.goes_on();
    assert_eq!(thread.begins(), "b1");
    ask(&asks, 2, "b2");
    for next in ["c1", "a3", "b2"] {
        thread.goes_on();
        assert_eq!(thread.begins(), next);
    }
    thread.goes_on();

    let answered: Vec<(u64, String)> = (0..5)
        .map(|_| next_answer(&answers))
        .map(|colored| (colored.block, colored.version))
        .collect();
    let expected = [(1, "a1"), (2, "b1"), (3, "c1"), (1, "a3"), (2, "b2")];
    assert_eq!(
        answered,
        expected.map(|(block, version)| (block, version.to_string()))
    );
    assert!(answers.is_empty());
}

/// A rename changes the file's name and no version.
#[test]
fn of_a_renamed_file_only_the_new_name_is_colored() {
    let (thread, (asks, answers)) = thread_in_turn();
    ask(&asks, 2, "first");
    assert_eq!(thread.begins(), "first");

    for file in ["src/a.rs", "src/a.toml"] {
        let renamed = ColorsOwed {
            file: file.to_string(),
            ..owed(1, "a1")
        };
        asks.try_send(renamed).unwrap();
    }
    thread.goes_on();
    thread.goes_on();

    next_answer(&answers);
    assert_eq!(
        next_answer(&answers),
        Colored {
            block: 1,
            version: "a1".to_string(),
            file: "src/a.toml".to_string(),
            lines: (1, 1),
            spans: vec![keyword()],
        }
    );
}

/// The block keeps the colors it has. The text is not tried again, and the next one is.
#[test]
fn a_text_that_cannot_be_colored_is_left_out_and_the_thread_goes_on() {
    let (thread, (asks, answers)) = thread_in_turn();
    let thread = thread.never_held();

    ask(&asks, 1, FAULTY);
    ask(&asks, 2, "b1");
    assert_eq!(next_answer(&answers).version, "b1");
    ask(&asks, 1, "a2");
    assert_eq!(next_answer(&answers).version, "a2");

    drop(asks);
    assert_eq!(thread.texts_until_it_ends(), [FAULTY, "b1", "a2"]);
}

#[gpui::test]
fn the_thread_ends_with_the_window(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let core = TestCore::holding("one\n");
    let (thread, coloring) = thread_in_turn();
    let thread = thread.never_held();
    let (window, cx) = window_colored_by(coloring, core.settled_view(A_PATH), cx);

    drop(window);
    cx.simulate_keystrokes(": q enter");
    cx.run_until_parked();

    assert!(thread.texts_until_it_ends().is_empty());
}

// --- What a test asks, and the thread it follows -----------------------------------------------------

fn ask(asks: &Sender<ColorsOwed>, block: u64, text: &str) {
    asks.try_send(owed(block, text)).unwrap();
}

/// The colors of `text`, whose version is named as the text is.
fn owed(block: u64, text: &str) -> ColorsOwed {
    ColorsOwed {
        block,
        version: text.to_string(),
        file: "src/a.rs".to_string(),
        lines: (1, 1),
        text: text.to_string(),
    }
}

fn keyword() -> Span {
    Span {
        bytes: 0..1,
        color: Color::Keyword,
    }
}

/// A thread that colors with [`ColorsInTurn`], and what the test follows it with.
fn thread_in_turn() -> (Thread, Coloring) {
    let (tells, begun) = mpsc::channel();
    let (lets_go_on, waits) = mpsc::channel();
    let coloring = color_on_a_thread(Box::new(ColorsInTurn { tells, waits }));
    (Thread { begun, lets_go_on }, coloring)
}

/// Tells of each text as it begins with it, and gives the colors once the test lets it go on.
struct ColorsInTurn {
    tells: mpsc::Sender<String>,
    waits: mpsc::Receiver<()>,
}

impl Colors for ColorsInTurn {
    fn color(&self, _file: &str, text: &str) -> Vec<Span> {
        self.tells.send(text.to_string()).unwrap();
        // A test that holds nothing up has let go of the other end.
        let _ = self.waits.recv();
        assert_ne!(text, FAULTY, "a text that cannot be colored");
        vec![keyword()]
    }
}

/// The test's side of a thread that colors in turn.
struct Thread {
    begun: mpsc::Receiver<String>,
    lets_go_on: mpsc::Sender<()>,
}

impl Thread {
    /// The text that the thread begins with next.
    fn begins(&self) -> String {
        self.begun.recv_timeout(WAIT).expect("a text is begun")
    }

    /// Lets the thread give the colors of one text.
    fn goes_on(&self) {
        self.lets_go_on.send(()).unwrap();
    }

    /// The same thread, which from now on waits for nobody.
    fn never_held(self) -> ThreadNeverHeld {
        ThreadNeverHeld { begun: self.begun }
    }
}

struct ThreadNeverHeld {
    begun: mpsc::Receiver<String>,
}

impl ThreadNeverHeld {
    /// Every text that the thread began with, once it has ended: its colors go with it.
    fn texts_until_it_ends(&self) -> Vec<String> {
        let mut texts = Vec::new();
        loop {
            match self.begun.recv_timeout(WAIT) {
                Ok(text) => texts.push(text),
                Err(mpsc::RecvTimeoutError::Disconnected) => return texts,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("the thread goes on"),
            }
        }
    }
}
