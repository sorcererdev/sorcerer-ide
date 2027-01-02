//! Blocks whose agents are at work, a window over them, and the time of a test: it goes on only as the test says.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{Entity, TestAppContext, VisualTestContext};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, WireBlock, WireDocument, WireDoing, WireRole, WireTask,
};
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::document_window::DocumentWindow;

use super::core::{Settled, TestCore};
use super::link::TestLink;
use super::window::{frames_until_it_rests, next_frame, window_of_20_rows};

/// When the agents of these blocks began, in seconds since the start of 1970.
pub const BEGAN_AT: u64 = 100;

thread_local! {
    /// The time of day of the test on this thread, since the start of 1970.
    static NOW: Cell<Duration> = const { Cell::new(Duration::from_secs(BEGAN_AT + 4)) };
}

fn time_of_the_test() -> SystemTime {
    SystemTime::UNIX_EPOCH + NOW.get()
}

/// A question of one line, `why`. Its state is `open`, `at_work`, `done` or `failed`.
pub fn question(number: u64, state: &str) -> WireBlock {
    let role = WireRole {
        kind: "question".to_string(),
        of: None,
        closed: false,
        state: Some(state.to_string()),
        at: Some(BEGAN_AT),
        why: None,
        place: None,
        changed: 0,
        offered: 0,
        sent: None,
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..text_of_lines(number, 1)
    }
}

/// A block with no role, of so many lines.
pub fn text_of_lines(number: u64, lines: usize) -> WireBlock {
    WireBlock {
        number,
        file: format!("src/block_{number}.rs"),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, lines),
        text: "why\n".repeat(lines),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: Vec::new(),
        taken_out: Vec::new(),
        brought: None,
        role: None,
    }
}

/// A view of `blocks`, whose link tells only what the test tells it.
pub fn view_over(core: &TestCore, blocks: Vec<WireBlock>) -> Settled {
    let document = Answer::Document(WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks,
    });
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    view.take(Input::FromCore(Message::Reply(Reply::Ok(document))));
    let link = InProcessCoreLink::watching(&core.core, "main").unwrap();
    let (messages, for_the_window) = async_channel::unbounded();
    let link = TestLink::of(link, messages);
    Settled {
        view,
        link: Arc::new(link),
        messages: for_the_window,
    }
}

/// A window of 20 rows over `blocks`, which a person has just come to, at rest but for what is at work. Its time is that
/// of the test: 4 seconds after the agents began.
pub fn window_at_work<'a>(
    core: &TestCore,
    blocks: Vec<WireBlock>,
    moves: Moves,
    cx: &'a mut TestAppContext,
) -> (
    Entity<DocumentWindow>,
    Arc<TestLink>,
    &'a mut VisualTestContext,
) {
    let settled = view_over(core, blocks);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    window.update(cx, |window, cx| {
        window.take_the_time_from(time_of_the_test);
        cx.notify();
    });
    leave(cx);
    cx.update(|_, cx| cx.set_reduce_motion(moves == Moves::No));
    come_back(cx);
    (window, link, cx)
}

/// Whether the movement is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    Yes,
    No,
}

pub fn leave(cx: &mut VisualTestContext) {
    cx.deactivate_window();
    cx.run_until_parked();
}

pub fn come_back(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

/// The time goes on, and no frame of the display comes.
pub fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
    let passed = Duration::from_millis(milliseconds);
    NOW.set(NOW.get() + passed);
    cx.executor().advance_clock(passed);
    cx.run_until_parked();
}

/// The next frame of the display comes so much later, if the window has asked for one. Says whether it has.
pub fn frame_after(milliseconds: u64, cx: &mut VisualTestContext) -> bool {
    wait(milliseconds, cx);
    next_frame(Duration::ZERO, cx)
}

/// What slides in the window is in its place. Nobody may be at work in sight, as that never ends.
pub fn comes_to_rest(cx: &mut VisualTestContext) {
    frames_until_it_rests(cx);
}

/// The core tells the window that these are the blocks now. `list` counts what it tells of them, from 1.
pub fn are_now(list: u64, blocks: Vec<WireBlock>, link: &TestLink, cx: &mut VisualTestContext) {
    let changed = Push::BlocksChanged {
        document: "main".to_string(),
        list,
        order: blocks.iter().map(|block| block.number).collect(),
        blocks,
        by: None,
    };
    link.tell(FromTheLink::Message(Box::new(Message::Push(changed))));
    cx.run_until_parked();
}

/// The core tells the window of one task, number `number`, which is at work.
pub fn is_told_of_the_task(number: u64, link: &TestLink, cx: &mut VisualTestContext) {
    tell_of(task(number), link, cx);
}

/// The agent that works on block `block` calls `read_node` in `file`, and has said nothing.
pub fn reads(block: u64, file: &str, link: &TestLink, cx: &mut VisualTestContext) {
    let doing = WireDoing {
        is: "calls".to_string(),
        tool: Some("read_node".to_string()),
        about: Some(file.to_string()),
    };
    let task = WireTask {
        doing: Some(doing),
        in_block: Some(block),
        ..task(block)
    };
    tell_of(task, link, cx);
}

/// The agent that works on block `block` has written `words`.
pub fn says(block: u64, words: &str, link: &TestLink, cx: &mut VisualTestContext) {
    let doing = WireDoing {
        is: "says".to_string(),
        tool: None,
        about: None,
    };
    let task = WireTask {
        doing: Some(doing),
        words: words.to_string(),
        in_block: Some(block),
        ..task(block)
    };
    tell_of(task, link, cx);
}

fn tell_of(task: WireTask, link: &TestLink, cx: &mut VisualTestContext) {
    let told = Push::Tasks {
        working: 1,
        tasks: vec![task],
    };
    link.tell(FromTheLink::Message(Box::new(Message::Push(told))));
    cx.run_until_parked();
}

/// A task that is at work, of which nothing more is known.
fn task(number: u64) -> WireTask {
    WireTask {
        number,
        title: "why".to_string(),
        file: "src/a.rs".to_string(),
        lines: (1, 1),
        instruction: "why".to_string(),
        given_at: BEGAN_AT,
        state: "working".to_string(),
        tool: None,
        why: None,
        words: String::new(),
        doing: None,
        session: None,
        noted: false,
        in_block: None,
    }
}
