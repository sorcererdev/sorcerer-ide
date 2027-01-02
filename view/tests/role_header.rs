//! What the header of a block with a role says. The messages are made by hand.

mod support;

use sorcerer_ide::protocol::messages::{WireBlock, WirePlaceAsked, WireRole};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::local_time::LocalTime;
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, pushed, replacing, role};
use support::{block, document_at, press, view_of_blocks_with_mapping};

/// 2026-12-31 15:31 in UTC.
const AT: u64 = 1_798_731_060;

fn is(kind: &str, state: &str, at: Option<u64>) -> WireRole {
    WireRole {
        state: Some(state.to_string()),
        at,
        ..role(kind)
    }
}

fn with(block: WireBlock, role: WireRole) -> WireBlock {
    let role = Some(Box::new(role));
    WireBlock { role, ..block }
}

fn view_of(blocks: Vec<WireBlock>) -> View {
    let mapping = "name = \"test\"\nparent = \"vim\"\n";
    let mut view = view_of_blocks_with_mapping(mapping, Vec::new());
    view.take(document_at(0, blocks));
    view
}

fn headers(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Header { text, .. } => Some(text),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    })
    .collect()
}

fn header_of(role: WireRole) -> String {
    headers(&view_of(vec![with(block(1, "one\n"), role)])).swap_remove(0)
}

#[test]
fn a_header_says_what_its_block_is_and_how_far() {
    let said = [
        (role("text"), "text"),
        (role("answer"), "answer"),
        (is("question", "open", None), "○ question"),
        (is("task", "open", None), "□ task"),
        (is("question", "at_work", Some(AT)), "✦ question"),
        (is("task", "at_work", Some(AT)), "✦ task"),
        (
            is("question", "done", Some(AT)),
            "● question  answered 12-31 15:31",
        ),
        (is("task", "done", Some(AT)), "■ task  done 12-31 15:31"),
        (is("question", "done", None), "● question  answered"),
        (is("task", "failed", None), "✗ task  failed"),
    ];
    for (role, header) in said {
        assert_eq!(header_of(role), header);
    }
}

#[test]
fn a_failed_one_says_why_and_a_place_stands_behind_the_kind() {
    let failed = WireRole {
        why: Some("claude ended with no answer".to_string()),
        ..is("task", "failed", Some(AT))
    };
    let header = "✗ task  failed 12-31 15:31: claude ended with no answer";
    assert_eq!(header_of(failed), header);

    let asked = WireRole {
        place: Some(WirePlaceAsked {
            file: "src/clock.rs".to_string(),
            lines: (35, 37),
        }),
        ..is("question", "open", None)
    };
    assert_eq!(header_of(asked), "○ question  src/clock.rs:35");
}

#[test]
fn how_much_an_agent_changed_is_behind_all_that_became_of_it() {
    let changed = |role: WireRole| WireRole { changed: 2, ..role };
    let failed = WireRole {
        why: Some("claude ended with no answer".to_string()),
        ..is("task", "failed", Some(AT))
    };
    let said = [
        (
            is("task", "done", Some(AT)),
            "■ task  done 12-31 15:31 · 2 changed",
        ),
        (
            failed,
            "✗ task  failed 12-31 15:31: claude ended with no answer · 2 changed",
        ),
        (is("task", "open", None), "□ task · 2 changed"),
    ];
    for (role, header) in said {
        assert_eq!(header_of(changed(role)), header);
    }
}

/// The header where nothing is beside it: the block asked, and no answer of it is shown.
#[test]
fn the_places_that_an_agent_offers_are_at_the_end() {
    let offers = |offered: usize, role: WireRole| WireRole { offered, ..role };
    let changed = WireRole {
        changed: 2,
        ..is("task", "done", Some(AT))
    };
    let said = [
        (
            offers(3, changed),
            "■ task  done 12-31 15:31 · 2 changed · 3 places",
        ),
        (
            offers(1, is("question", "done", None)),
            "● question  answered · 1 place",
        ),
        // `enter` gives these again, so it cannot lead to the places.
        (
            offers(1, is("question", "failed", None)),
            "✗ question  failed",
        ),
    ];
    for (role, header) in said {
        assert_eq!(header_of(role), header);
    }
}

/// Each number is told once: that of the places stands with the answer, and not with what was asked as well.
#[test]
fn a_question_with_an_answer_leaves_the_places_to_that() {
    for (offered, places) in [(3, "answer · 3 places"), (1, "answer · 1 place")] {
        let asked = WireRole {
            offered,
            ..is("question", "done", None)
        };
        let answer = WireRole {
            of: Some(1),
            ..role("answer")
        };
        let blocks = vec![
            with(block(1, "why\n"), asked),
            with(block(2, "so\n"), answer),
        ];

        assert_eq!(headers(&view_of(blocks)), ["● question  answered", places]);
    }
}

#[test]
fn code_among_the_notes_says_its_file_and_its_first_line() {
    let now = WireBlock {
        kind: "function_item".to_string(),
        first_line: "fn now(&self) -> SystemTime {".to_string(),
        ..with(block(1, "fn now(&self) -> SystemTime {\n"), role("code"))
    };
    let file = now.file.clone();
    let lost = WireBlock {
        number: 2,
        state: "lost".to_string(),
        ..now.clone()
    };
    let whole = WireBlock {
        number: 3,
        kind: "file".to_string(),
        ..now.clone()
    };
    let now_text = format!("code  {file}  fn now(&self) -> SystemTime {{");

    assert_eq!(
        headers(&view_of(vec![now, lost, whole])),
        [
            now_text.clone(),
            format!("{now_text}  lost"),
            format!("code  {file}")
        ]
    );
}

#[test]
fn what_this_window_does_not_know_is_its_word() {
    assert_eq!(header_of(role("plan")), "plan");
    assert_eq!(header_of(is("task", "asleep", None)), "task  asleep");
}

#[test]
fn the_times_are_those_of_the_person() {
    let role = is("task", "done", Some(AT));
    let mut view = view_of(Vec::new()).with_local_time(LocalTime::east_of_utc(|_| -18_000));
    view.take(document_at(0, vec![with(block(1, "one\n"), role)]));

    assert_eq!(headers(&view), ["■ task  done 12-31 10:31"]);
}

#[test]
fn unsaved_and_lost_stand_behind_the_role() {
    let unsaved = WireBlock {
        unsaved: true,
        ..with(block(1, "one\n"), role("text"))
    };
    let lost = WireBlock {
        state: "lost".to_string(),
        kind: "file".to_string(),
        ..with(block(2, ""), role("answer"))
    };

    assert_eq!(
        headers(&view_of(vec![unsaved, lost])),
        ["text  unsaved", "answer  lost"]
    );
}

#[test]
fn a_state_that_changes_changes_the_header_and_no_row_of_the_text() {
    let asked = with(block(1, "one\ntwo\n"), is("question", "open", None));
    let mut view = view_of(vec![asked.clone()]);
    let rows = view.frame().rows;

    let at_work = with(asked, is("question", "at_work", Some(AT)));
    view.take(list_changed(1, &[1], vec![at_work]));

    assert_eq!(headers(&view), ["✦ question"]);
    assert_eq!(view.frame().rows[1..3], rows[1..]);
    assert!(matches!(&view.frame().rows[3..], [Row::Doing { .. }]));
}

/// The push was on its way as the person typed, so its text is the older one. The role is the newer one all the same.
#[test]
fn a_role_is_taken_from_a_push_with_an_older_text() {
    let asked = with(block(1, "one\n"), is("question", "open", None));
    let mut view = view_of(vec![asked.clone()]);
    view.take(pushed(replacing(1, (0, 0), "x")));

    let at_work = with(asked, is("question", "at_work", Some(AT)));
    view.take(list_changed(1, &[1], vec![at_work]));

    assert!(headers(&view)[0].starts_with("✦ question"));
    assert_eq!(view.blocks()[0].text, "xone\n");
}

#[test]
fn a_role_is_taken_from_a_push_with_no_text() {
    let asked = with(block(1, "one\n"), is("question", "open", None));
    let mut view = view_of(vec![asked.clone()]);

    let lost = WireBlock {
        state: "lost".to_string(),
        text: String::new(),
        kind: "file".to_string(),
        ..with(asked, is("question", "done", None))
    };
    view.take(list_changed(1, &[1], vec![lost]));

    assert_eq!(headers(&view), ["● question  answered  lost"]);
    assert_eq!(view.blocks()[0].text, "one\n");
}

// --- The clock ------------------------------------------------------------------------------------

/// A question that was asked in the code, `state` since `AT`.
fn asked_in_the_code(state: &str) -> WireRole {
    WireRole {
        place: Some(WirePlaceAsked {
            file: "src/clock.rs".to_string(),
            lines: (35, 37),
        }),
        ..is("question", state, Some(AT))
    }
}

/// What stands at the end of the header on row 0, with the blanks before it. `None` with no agent at work.
fn clock(view: &View) -> Option<String> {
    let Row::Header { at_work, .. } = view.frame().rows.swap_remove(0) else {
        panic!("row 0 is no header");
    };
    at_work.and_then(|at_work| at_work.clock)
}

/// The header on row 0 as it is drawn, with its clock.
fn drawn(view: &View) -> String {
    headers(view).swap_remove(0) + &clock(view).unwrap_or_default()
}

fn at_work_in(columns: usize) -> View {
    let mut view = view_of(vec![with(block(1, "why\n"), asked_in_the_code("at_work"))]);
    view.take(Input::Width { columns });
    view.take(Input::TimeIs { seconds: AT + 4 });
    view
}

#[test]
fn a_clock_at_the_last_column_counts_how_long_an_agent_works() {
    let mut view = at_work_in(80);
    let counts = [(0, "0:04"), (1, "0:05"), (746, "12:30"), (3_746, "1:02:30")];
    for (later, clock) in counts {
        let seconds = AT + 4 + later;
        view.take(Input::TimeIs { seconds });

        let header = drawn(&view);
        assert!(
            header.starts_with("✦ question  src/clock.rs:35  "),
            "{header}"
        );
        assert!(header.ends_with(&format!("  {clock}")), "{header}");
        assert_eq!(header.chars().count(), 80);
    }
}

#[test]
fn a_header_that_is_too_long_is_cut_before_the_clock() {
    assert_eq!(drawn(&at_work_in(24)), "✦ question  src/c…  0:04");
    for columns in 0..10 {
        // No header of a window so narrow can be read, and none takes a letter that is not there.
        assert!(drawn(&at_work_in(columns)).ends_with("0:04"));
    }
}

/// The window has not told the time, or the core does not know since when the agent works.
#[test]
fn with_no_time_there_is_no_clock() {
    let untold = view_of(vec![with(block(1, "one\n"), asked_in_the_code("at_work"))]);
    assert_eq!(drawn(&untold), "✦ question  src/clock.rs:35");

    let mut unknown = view_of(vec![with(block(1, "one\n"), is("task", "at_work", None))]);
    unknown.take(Input::TimeIs { seconds: AT });
    assert_eq!(drawn(&unknown), "✦ task  at work");
}

#[test]
fn at_the_end_the_clock_gives_way_to_when_that_was() {
    let mut view = at_work_in(80);

    let done = with(block(1, "why\n"), asked_in_the_code("done"));
    view.take(list_changed(1, &[1], vec![done]));

    let header = "● question  src/clock.rs:35  answered 12-31 15:31";
    assert_eq!(drawn(&view), header);
    assert_eq!(clock(&view), None);
}

/// The time is no key, so the next key goes on from the one before.
#[test]
fn the_time_ends_nothing_that_has_begun() {
    let mut view = at_work_in(80);
    press(&mut view, "g");
    view.take(Input::TimeIs { seconds: AT + 5 });
    assert_eq!(view.pending_keys(), "g");
}
