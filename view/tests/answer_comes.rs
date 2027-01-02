//! The answer of an agent comes as a block where its words stood, and no row moves: over a core that serves in the process, after
//! each message that it sends.

mod support;

use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::two_buffers::{NOTES, TwoBuffers};
use support::{TestCore, rows_drawn};

/// More rows than any of these answers has.
const ALL_ROWS: usize = 2_000;

fn text_of(row: &Row) -> String {
    match row {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Header { text, .. } | Row::Doing { text, .. } => text.clone(),
        Row::Gap => String::new(),
    }
}

fn notes_shown(two: &TwoBuffers) -> Frame {
    two.view(Buffer::Notes).frame()
}

/// The notes with a question and a text below it, in a window with room for everything. The agent of the question has written
/// `words`, the last line of which is `last`.
fn with_the_words(words: &str, last: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "- [?] why?\nmore\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p");
    two.buffers.take(Input::Resize { rows: ALL_ROWS });
    two.press("enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.writes(0, words);
    let has_all = |view: &View| view.frame().rows.iter().any(|row| text_of(row) == last);
    two.take_until(Buffer::Notes, has_all);
    two
}

/// The agent ends with `words`. After each message until the task is over the rows are those of before, but for the header of
/// the question where the window has it.
#[track_caller]
fn ends_and_no_row_moves(two: &mut TwoBuffers, words: &str) {
    let before = rows_drawn(&notes_shown(two));
    let without_the_question = usize::from(text_of(&before[0]).contains("question"));
    two.core.task_agents.is_done(0, words);
    while !two.has_heard_that_the_tasks_are_over() {
        let message = two.notes.next_soon();
        two.buffers
            .take_for(Buffer::Notes, Input::FromCore(message));
        let rows = rows_drawn(&notes_shown(two));
        assert_eq!(rows[without_the_question..], before[without_the_question..]);
    }
    two.settle();
    let kinds: Vec<String> = two.listed_in_the_notes();
    assert!(kinds[1].starts_with("1 answer: "), "{kinds:?}");
    assert_eq!(kinds.len(), 3);
}

#[test]
fn no_row_moves_as_the_answer_comes() {
    let of_8_kib: String = (0..1_000).map(|line| format!("line {line:04}\n")).collect();
    let last_kept = of_8_kib[..8 * 1024].trim_end().lines().last().unwrap();
    let answers = [
        ("It is so.\nAnd so.", "And so."),
        (
            "Two:\n\n- one\n  - in it\n- two\n\n```\nlet a = 1;",
            "let a = 1;",
        ),
        ("one\r\n\ttwo\tthree\r\nfour  \r\n\r\nfive\r\n", "five"),
        (&of_8_kib, last_kept),
    ];
    for (words, last) in answers {
        let mut two = with_the_words(words, last);
        ends_and_no_row_moves(&mut two, words);
    }
}

#[test]
fn no_row_moves_where_the_middle_of_it_is_read() {
    let words: String = (0..200).map(|line| format!("line {line}\n")).collect();
    let mut two = with_the_words(&words, "line 199");
    two.buffers.take(Input::Resize { rows: 20 });
    two.buffers.take(Input::Wheel { rows: 100 });
    assert!(text_of(&notes_shown(&two).rows[5]).starts_with("line"));

    ends_and_no_row_moves(&mut two, &words);
}

/// The end of an agent is no step, so `u` is about what the person did last.
#[test]
fn an_undo_after_the_end_is_of_the_person() {
    let mut two = with_the_words("It is so.", "It is so.");
    two.press("j A x escape");

    two.core.task_agents.is_done(0, "It is so.");
    two.take_the_answer_of_the_task("It is so.");
    assert!(two.listed_in_the_notes()[2].ends_with("morex"));
    two.press("u");

    let after = [
        "0 question done: why?",
        "1 answer: It is so.",
        "0 text: more",
    ];
    assert_eq!(two.listed_in_the_notes(), after);
}
