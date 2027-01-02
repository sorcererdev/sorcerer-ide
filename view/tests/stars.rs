//! Where the star stands that says that an agent is at work: in the header of its block, in that of its task, and in the
//! status row. The messages are made by hand.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Message, Push, WireBlock, WireRole, WireTask};
use sorcerer_ide_view::buffers::{Buffer, Buffers};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::star::Star;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, role};
use support::{block, document_at, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

fn is(kind: &str, state: Option<&str>) -> WireRole {
    WireRole {
        state: state.map(str::to_string),
        ..role(kind)
    }
}

fn with(number: u64, role: WireRole) -> WireBlock {
    WireBlock {
        role: Some(Box::new(role)),
        ..block(number, "one\n")
    }
}

fn view_of(blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    view.take(document_at(0, blocks));
    view.take(Input::Resize { rows: 30 });
    view
}

/// What stands from each star of a header on, or `None` for a header without one.
fn from_the_stars(view: &View) -> Vec<Option<String>> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Header { text, star, .. } => Some(star.map(|star| text[star..].to_string())),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    })
    .collect()
}

fn task(number: u64, state: &str) -> WireTask {
    WireTask {
        number,
        title: "go".to_string(),
        file: "src/a.rs".to_string(),
        lines: (2, 4),
        instruction: "go".to_string(),
        given_at: 0,
        state: state.to_string(),
        tool: None,
        why: None,
        words: String::new(),
        doing: None,
        session: None,
        noted: false,
        in_block: None,
    }
}

fn told(working: usize, tasks: Vec<WireTask>) -> Input {
    Input::FromCore(Message::Push(Push::Tasks { working, tasks }))
}

/// The status, and what stands in it from its star on.
fn status(frame: &Frame) -> (&str, Option<&str>) {
    (
        &frame.status,
        frame.status_star.map(|star| &frame.status[star..]),
    )
}

// --- The header of a block -------------------------------------------------------------------------

#[test]
fn a_block_has_the_star_while_an_agent_is_at_work_on_it() {
    let view = view_of(vec![
        with(1, is("text", None)),
        with(2, is("question", Some("at_work"))),
        with(3, is("task", Some("at_work"))),
        with(4, is("task", Some("done"))),
        with(5, is("question", Some("open"))),
    ]);

    let expected = [
        None,
        Some("✦ question  at work".to_string()),
        Some("✦ task  at work".to_string()),
        None,
        None,
    ];
    assert_eq!(from_the_stars(&view), expected);
    assert!(view.frame().has_a_star_in_sight());
}

/// The reason of a failure is text of somebody else, and a star in it is a letter.
#[test]
fn a_star_in_a_reason_is_a_letter() {
    let failed = WireRole {
        why: Some("✦ no answer".to_string()),
        ..is("task", Some("failed"))
    };
    let view = view_of(vec![with(1, failed)]);

    assert_eq!(from_the_stars(&view), [None]);
    assert!(!view.frame().has_a_star_in_sight());
}

#[test]
fn a_star_that_is_scrolled_away_is_not_in_sight() {
    let at_work = with(1, is("task", Some("at_work")));
    let mut view = view_of(vec![at_work, block(2, &"line\n".repeat(20))]);
    view.take(Input::Resize { rows: 5 });
    assert!(view.frame().has_a_star_in_sight());

    view.take(Input::Wheel { rows: 8 });
    assert!(!view.frame().has_a_star_in_sight());
}

// --- The status row --------------------------------------------------------------------------------

#[test]
fn the_status_row_says_how_many_are_at_work() {
    let mut view = view_of(vec![block(1, "one\n")]);
    assert_eq!(status(&view.frame()), ("main  1 block", None));

    view.take(told(1, Vec::new()));
    let frame = view.frame();
    let expected = ("main  1 block  ✦ 1 at work", Some("✦ 1 at work"));
    assert_eq!(status(&frame), expected);
    assert!(frame.has_a_star_in_sight());

    view.take(told(0, Vec::new()));
    assert_eq!(status(&view.frame()), ("main  1 block", None));
    assert!(!view.frame().has_a_star_in_sight());
}

/// A prompt has the status row for itself.
#[test]
fn the_star_of_the_status_row_is_not_seen_behind_a_prompt() {
    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(told(1, Vec::new()));
    press(&mut view, ":");

    assert!(!view.frame().has_a_star_in_sight());
}

/// A task that an agent works on since the second `since`.
fn begun_at(number: u64, since: u64) -> WireTask {
    WireTask {
        given_at: since,
        ..task(number, "working")
    }
}

/// With two at work the clock is that of the one that began first. One that is over has none.
#[test]
fn the_status_row_counts_how_long_the_first_works() {
    let over = WireTask {
        given_at: 10,
        ..task(1, "done")
    };
    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(told(1, vec![over.clone(), begun_at(2, 100)]));
    assert_eq!(view.frame().status, "main  1 block  ✦ 1 at work");
    assert!(!view.frame().is_at_work);

    view.take(Input::TimeIs { seconds: 104 });
    let frame = view.frame();
    let expected = ("main  1 block  ✦ 1 at work 0:04", Some("✦ 1 at work 0:04"));
    assert_eq!(status(&frame), expected);
    assert!(frame.is_at_work);

    let two = vec![over.clone(), begun_at(3, 103), begun_at(2, 100)];
    view.take(told(2, two));
    assert_eq!(view.frame().status, "main  1 block  ✦ 2 at work 0:04");

    view.take(told(0, vec![over]));
    assert_eq!(view.frame().status, "main  1 block");
    assert!(!view.frame().is_at_work);
}

/// An open prompt has the status row for itself, so nothing counts there.
#[test]
fn no_clock_is_seen_behind_a_prompt() {
    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(Input::TimeIs { seconds: 104 });
    view.take(told(1, vec![begun_at(2, 100)]));
    press(&mut view, ":");

    assert!(!view.frame().is_at_work);
}

/// Notes that come later have the time too.
#[test]
fn both_panes_have_the_time() {
    let view = |blocks| {
        let mut view = View::opening(None, Box::new(NoColors), default_mapping());
        view.take(document_at(0, blocks));
        view.take(told(1, vec![begun_at(2, 100)]));
        view
    };
    let mut buffers = Buffers::of(view(vec![block(1, "one\n")]));
    buffers.take(Input::TimeIs { seconds: 104 });
    buffers.take_in_the_notes(view(Vec::new()));
    let counts = |buffers: &Buffers, clock: &str| {
        for buffer in [Buffer::Code, Buffer::Notes] {
            let status = buffers.frame_of(buffer).status.clone();
            assert!(status.ends_with(clock), "{status}");
        }
    };
    counts(&buffers, "✦ 1 at work 0:04");

    buffers.take(Input::TimeIs { seconds: 105 });
    counts(&buffers, "✦ 1 at work 0:05");
}

// --- The header of a task --------------------------------------------------------------------------

#[test]
fn a_task_has_the_star_until_its_program_has_ended() {
    let states = [
        ("starting", Some("✦ task 1  go  starting    s stops it")),
        (
            "working",
            Some("✦ task 1  go  working since 00:00    s stops it"),
        ),
        ("stopping", Some("✦ task 1  go  stopping")),
        ("done", None),
        ("stopped", None),
        ("failed", None),
    ];
    for (state, from_the_star) in states {
        let mut view = view_of(vec![block(1, "one\n")]);
        view.take(told(1, vec![task(1, state)]));
        press(&mut view, "space r");
        view.next_request().expect("the core is asked");
        view.take(answered(Answer::ToReview { groups: Vec::new() }));

        let frame = view.frame();
        let row = &frame.panel.as_ref().expect("the panel is open").rows[0];
        let said = row.star.map(|star| &row.text[star..]);
        assert_eq!(said, from_the_star, "{state}: {}", row.text);
        assert_eq!(frame.has_a_star_in_sight(), from_the_star.is_some());
    }
}

// --- Bright and faint ------------------------------------------------------------------------------

#[test]
fn the_stars_of_both_panes_turn_together() {
    let view = |blocks| {
        let mut view = View::opening(None, Box::new(NoColors), default_mapping());
        view.take(document_at(0, blocks));
        view
    };
    let mut buffers = Buffers::of(view(vec![block(1, "one\n")]));
    buffers.take(Input::StarsMoveOn);
    // The notes come once the stars have moved already.
    buffers.take_in_the_notes(view(Vec::new()));
    let stars = |buffers: &Buffers| {
        [Buffer::Code, Buffer::Notes].map(|buffer| buffers.frame_of(buffer).stars_are)
    };
    assert_eq!(stars(&buffers), [Star::Faint; 2]);

    buffers.take(Input::StarsMoveOn);
    assert_eq!(stars(&buffers), [Star::Bright; 2]);
    buffers.take(Input::StarsMoveOn);
    assert_eq!(stars(&buffers), [Star::Faint; 2]);
}
