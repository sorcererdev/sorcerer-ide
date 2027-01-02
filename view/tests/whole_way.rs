//! The whole way from the start page: what a person asks there, what its agent brings, its answer in the notes, and back.

mod support;

use sorcerer_ide_view::buffers::{Buffer, Buffers};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::{Cursor, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use support::two_buffers::{NOTES, TwoBuffers, some_block_has};
use support::{A_PATH, RecordingLink, SYSTEM_CLOCK_PATH, TestCore, rows_drawn};

const NOW: &str = "fn now(&self) -> SystemTime {";
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// A window on an empty document, with the note `a wish`. The notes were shown once, and the code has the keys.
fn on_the_start_page() -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a wish\n");
    let code = View::opening(None, Box::new(NoColors), default_mapping());
    let notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    let mut buffers = Buffers::of(code);
    buffers.take_in_the_notes(notes);
    let mut two = TwoBuffers {
        buffers,
        code: core.watching_main(),
        notes: RecordingLink::watching(&core.core, "notes").unwrap(),
        core,
        clipboard: None,
    };
    two.buffers.take(Input::Resize { rows: 20 });
    two.settle();
    two.press("space p space p");
    assert!(shows_the_start_page(&two));
    two
}

fn shows_the_start_page(two: &TwoBuffers) -> bool {
    two.view(Buffer::Code).shows_the_start_page()
}

/// The first agent brings a block of each of the two files. Its program says first that it calls the tool, by which the core
/// knows that the blocks are those of its task.
fn first_agent_brings_two_blocks(two: &mut TwoBuffers) {
    two.core.task_agents.connects(0);
    two.core.task_agents.calls(0, "add_blocks");
    two.core.agent_brings(A_PATH, NOW, "reads the time");
    two.core.agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    two.take_until(Buffer::Code, |view| view.blocks().len() == 2);
}

fn first_agent_answers(two: &mut TwoBuffers) {
    agent_answers(two, 0, "It is so.");
}

fn agent_answers(two: &mut TwoBuffers, program: usize, words: &str) {
    two.core.task_agents.is_done(program, words);
    two.take_until(Buffer::Notes, some_block_has(words));
    two.take_what_has_come();
}

fn press_and_hear(two: &mut TwoBuffers, keys: &str) {
    two.press(keys);
    two.take_what_has_come();
}

#[test]
fn what_is_asked_on_the_start_page_is_shown_and_answered_and_taken_back() {
    for (key, kind) in [("space q", "question"), ("space t", "task")] {
        let mut two = on_the_start_page();
        two.press(key);
        two.press("w h y enter");
        assert!(shows_the_start_page(&two));

        first_agent_brings_two_blocks(&mut two);
        first_agent_answers(&mut two);
        let notes = [
            "0 text: a wish".to_string(),
            format!("0 {kind} done: why"),
            "1 answer: It is so.".to_string(),
        ];
        assert_eq!(two.listed_in_the_notes(), notes);

        press_and_hear(&mut two, "u");
        assert!(shows_the_start_page(&two));
        assert_eq!(two.listed_in_the_notes(), notes);

        press_and_hear(&mut two, "ctrl-r");
        assert_eq!(two.view(Buffer::Code).blocks().len(), 2);
    }
}

/// The cursor was in the second block. Once both are gone there is nothing to go to.
#[test]
fn enter_on_the_done_task_goes_to_the_first_block_that_was_brought() {
    let mut two = on_the_start_page();
    two.press("space t g o enter");
    first_agent_brings_two_blocks(&mut two);
    first_agent_answers(&mut two);
    two.press("G");
    let head = |two: &TwoBuffers| two.view(Buffer::Code).selections()[0].head().block;
    let blocks = two.view(Buffer::Code).blocks();
    let (first, second) = (blocks[0].number, blocks[1].number);
    assert_eq!(head(&two), second);

    press_and_hear(&mut two, "space p j enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(head(&two), first);

    press_and_hear(&mut two, "u");
    press_and_hear(&mut two, "space p enter");
    assert!(shows_the_start_page(&two));
    let says = two.buffers.view().status().into_owned();
    assert_eq!(says, "task 1 has left nothing to review");
}

/// The answers come in another order than the questions were given in.
#[test]
fn two_that_are_given_at_once_on_the_start_page() {
    let mut two = on_the_start_page();
    two.press("space t o n e enter space q t w o enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.connects(1);
    agent_answers(&mut two, 1, "The second.");
    first_agent_answers(&mut two);

    let notes = [
        "0 text: a wish",
        "0 task done: one",
        "1 answer: It is so.",
        "0 question done: two",
        "1 answer: The second.",
    ];
    assert_eq!(two.listed_in_the_notes(), notes);
    assert!(shows_the_start_page(&two));
}

/// What the pane of the code shows, and where its cursor is.
fn code_shown(two: &TwoBuffers) -> (Vec<Row>, Option<Cursor>) {
    let frame = two.view(Buffer::Code).frame();
    (rows_drawn(&frame), frame.cursor)
}

fn has_a_row(text: &str) -> impl Fn(&View) -> bool + '_ {
    move |view| {
        let drawn = |row: &Row| match row {
            Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
            Row::Header { text, .. } | Row::Doing { text, .. } => text.clone(),
            Row::Gap => String::new(),
        };
        view.frame().rows.iter().any(|row| drawn(row) == text)
    }
}

/// The person goes on in the code. Nothing there moves from the question to its answer, and a key does what it always does.
#[test]
fn a_question_from_the_code_is_followed_with_the_keys_in_the_code() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p space p 3 j space q w h y enter");
    let before = code_shown(&two);
    two.take_until(Buffer::Notes, has_a_row("thinking"));
    let begun_at = two.view(Buffer::Notes).blocks()[0].role.as_ref();
    let seconds = begun_at.unwrap().at.unwrap() + 4;
    two.buffers.take(Input::TimeIs { seconds });
    let has_the_clock = |view: &View| view.frame().status.contains("1 at work 0:04");

    two.take_until(Buffer::Code, has_the_clock);
    two.core.task_agents.connects(0);
    two.core.task_agents.calls(0, "read_node");
    two.take_until(Buffer::Notes, has_a_row("reading"));
    assert_eq!(code_shown(&two), before);

    two.press("j k");
    two.core.task_agents.writes(0, "It is so.");
    two.take_until(Buffer::Notes, has_a_row("It is so."));
    assert!(!has_a_row("reading")(two.view(Buffer::Notes)));
    assert_eq!(code_shown(&two), before);
    assert!(has_the_clock(two.view(Buffer::Code)));

    agent_answers(&mut two, 0, "It is so.");
    assert!(has_a_row("It is so.")(two.view(Buffer::Notes)));
    assert_eq!(code_shown(&two), before);
    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert!(!two.view(Buffer::Code).frame().status.contains("at work"));
}
