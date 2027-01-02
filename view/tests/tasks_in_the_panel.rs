//! The tasks in the panel of what agents changed: their headers, what the keys do on them, and that what the core tells of
//! them never moves a row under the cursor.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireAgent, WireDoing, WireHunk, WireProgress, WireReviewGroup,
    WireReviewRow, WireRowIs, WireRowSeen, WireTask,
};
use sorcerer_ide::workspace::SessionNumber;
use sorcerer_ide_view::frame::{Frame, PanelRowIs};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused};
use support::{A_PATH, Desk, block, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const NOW_WITH_A_NOTE: &str =
    "fn now(&self) -> SystemTime {\n        // a note\n        self.time\n    }";

/// `time` in `self.time`, on line 36 of version A.
const IN_NOW: usize = 1033;

/// 14:05 on 12-29 of 1970, UTC.
const FIVE_PAST_TWO: u64 = 362 * 86_400 + 14 * 3_600 + 5 * 60;

// --- What the core says, by hand -------------------------------------------------------------------

/// Task `number` as it is once it was given.
fn task(number: u64, title: &str) -> WireTask {
    WireTask {
        number,
        title: title.to_string(),
        file: "src/a.rs".to_string(),
        lines: (2, 4),
        instruction: title.to_string(),
        given_at: FIVE_PAST_TWO,
        state: "starting".to_string(),
        tool: None,
        why: None,
        words: String::new(),
        doing: None,
        session: None,
        noted: false,
        in_block: None,
    }
}

fn working(number: u64, title: &str) -> WireTask {
    WireTask {
        state: "working".to_string(),
        ..task(number, title)
    }
}

fn done(number: u64, title: &str, words: &str) -> WireTask {
    WireTask {
        state: "done".to_string(),
        words: words.to_string(),
        ..task(number, title)
    }
}

/// What the core tells of the tasks, oldest first.
fn told(tasks: &[WireTask]) -> Input {
    let is_at_work =
        |task: &&WireTask| ["starting", "working", "stopping"].contains(&task.state.as_str());
    Input::FromCore(Message::Push(Push::Tasks {
        working: tasks.iter().filter(is_at_work).count(),
        tasks: tasks.to_vec(),
    }))
}

/// What the core tells of task `number` alone: its agent calls `tool`, and wrote ` on` behind byte `from` of its words.
fn progress(number: u64, tool: &str, from: usize) -> Input {
    let doing = WireDoing {
        is: "calls".to_string(),
        tool: Some(tool.to_string()),
        about: None,
    };
    let news = WireProgress {
        task: number,
        doing,
        from,
        text: " on".to_string(),
    };
    Input::FromCore(Message::Push(Push::Progress { tasks: vec![news] }))
}

fn agent(session: u64, client: &str) -> WireAgent {
    WireAgent {
        session,
        client: Some(client.to_string()),
        first_change: FIVE_PAST_TWO,
        of_this_run: true,
    }
}

/// The function `name` of `src/a.rs` with one new line, `line`.
fn a_function(name: &str, line: usize) -> WireReviewRow {
    WireReviewRow {
        file: "src/a.rs".to_string(),
        change: 1,
        what: WireRowIs::Definition {
            word: "fn".to_string(),
            name: name.to_string(),
        },
        lines: (line, line),
        hunks: vec![WireHunk {
            number: line as u64,
            first_line: line,
            new: vec!["new\n".to_string()],
            old: vec![],
            seen: format!("hunk {line}"),
        }],
        seen: format!("{name} {line}"),
    }
}

fn seen(name: &str, line: usize) -> WireRowSeen {
    a_function(name, line).as_seen()
}

fn of_the_task(number: u64, rows: Vec<WireReviewRow>) -> WireReviewGroup {
    WireReviewGroup {
        by: vec![agent(number + 10, &format!("task {number}  a title"))],
        rows,
        task: Some(number),
    }
}

fn of_session_1(rows: Vec<WireReviewRow>) -> WireReviewGroup {
    WireReviewGroup {
        by: vec![agent(1, "claude-code 2.1.337")],
        rows,
        task: None,
    }
}

/// A view that was told of `tasks`, with the panel open on `groups`.
fn view_with(tasks: &[WireTask], groups: Vec<WireReviewGroup>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\nb\nc\n")]);
    view.take(told(tasks));
    press(&mut view, "space r");
    assert_eq!(view.next_request(), Some(Request::ToReview));
    view.take(answered(Answer::ToReview { groups }));
    view
}

/// Task 1 with a row of `a`, and `b` by another agent. The cursor is on the row of `a`.
fn view_with_one_task_at_work() -> View {
    let groups = vec![
        of_the_task(1, vec![a_function("a", 1)]),
        of_session_1(vec![a_function("b", 2)]),
    ];
    view_with(&[working(1, "go")], groups)
}

fn accepted(rows: Vec<WireRowSeen>) -> Input {
    let changed = Vec::new();
    answered(Answer::Accepted {
        done: rows,
        changed,
    })
}

/// The title and the rows, as a person reads them.
fn read(view: &View) -> Vec<String> {
    let panel = view.frame().panel.expect("the panel is open");
    let rows = panel.rows.into_iter().map(|row| row.text);
    std::iter::once(panel.title).chain(rows).collect()
}

fn at_the_cursor(view: &View) -> String {
    let panel = view.frame().panel.expect("the panel is open");
    let row = &panel.rows[panel.cursor.expect("there is a row")];
    row.text.trim().to_string()
}

fn row_of_the_cursor(view: &View) -> Option<usize> {
    view.frame().panel.and_then(|panel| panel.cursor)
}

fn is_asking(view: &View) -> bool {
    view.context("prompt") == Some("question")
}

// --- What the panel shows --------------------------------------------------------------------------

#[test]
fn the_tasks_come_first_with_their_rows_and_the_newest_on_top() {
    let replacing = WireTask {
        tool: Some("replace_node".to_string()),
        ..working(2, "make now monotonic")
    };
    let tasks = [
        done(1, "add a test for at", "I added one.\nMore?"),
        replacing,
    ];
    let groups = vec![
        of_session_1(vec![a_function("a", 1)]),
        of_the_task(2, vec![a_function("now", 36)]),
    ];

    let view = view_with(&tasks, groups);

    let expected = [
        "to review: 2 changes by 2 agents",
        "▸ ✦ task 2  make now monotonic  working since 14:05: replace_node    s stops it",
        "    ▸ fn now  a.rs  36  +1",
        "▸ task 1  add a test for at  done: I added one.",
        "▾ session 1  claude-code  14:05",
        "    ▸ fn a    a.rs  1   +1",
    ];
    assert_eq!(read(&view), expected);
    assert_eq!(at_the_cursor(&view), "▸ fn now  a.rs  36  +1");
}

#[test]
fn the_header_goes_through_its_states() {
    let with_tool = |tool: &str| WireTask {
        tool: Some(tool.to_string()),
        ..working(1, "go")
    };
    let stopping = WireTask {
        state: "stopping".to_string(),
        ..task(1, "go")
    };
    let stopped = WireTask {
        state: "stopped".to_string(),
        words: "\n\nI was at `now`.\nIt".to_string(),
        ..task(1, "go")
    };
    let failed = WireTask {
        state: "failed".to_string(),
        why: Some("not logged in: run claude in a terminal".to_string()),
        words: "some words".to_string(),
        ..task(1, "go")
    };
    let mut view = view_with(&[task(1, "go")], vec![]);

    let states = [
        (task(1, "go"), "starting    s stops it"),
        (working(1, "go"), "working since 14:05    s stops it"),
        (
            with_tool("nodes"),
            "working since 14:05: nodes    s stops it",
        ),
        (
            with_tool("save_file"),
            "working since 14:05: save_file    s stops it",
        ),
        (stopping, "stopping"),
        (stopped, "stopped: I was at `now`."),
        (done(1, "go", "It is done."), "done: It is done."),
        (done(1, "go", " \n"), "done"),
        (failed, "failed: not logged in: run claude in a terminal"),
    ];
    for (task, state) in states {
        let is_at_work = ["starting", "working", "stopping"].contains(&task.state.as_str());
        let star = if is_at_work { "✦ " } else { "" };
        view.take(told(&[task]));
        assert_eq!(
            read(&view),
            ["nothing to review", &format!("▸ {star}task 1  go  {state}")]
        );
        assert_eq!(row_of_the_cursor(&view), Some(0));
    }
}

/// Task 2 is not among those that were told, and the words of task 1 have no byte 99. Neither changes anything.
#[test]
fn the_header_goes_with_the_progress_that_fits() {
    let mut view = view_with(&[working(1, "go")], vec![]);
    let nodes_since = "▸ ✦ task 1  go  working since 14:05: nodes    s stops it";

    view.take(progress(1, "nodes", 0));
    assert_eq!(read(&view)[1], nodes_since);

    for does_not_fit in [progress(2, "find", 0), progress(1, "find", 99)] {
        view.take(does_not_fit);
        assert_eq!(read(&view)[1], nodes_since);
    }
}

#[test]
fn tab_shows_all_the_words() {
    let given = WireTask {
        instruction: "make it faster, and do not touch the tests".to_string(),
        ..done(1, "make it", "First.\n\n\tan indent\u{7}\nLast.")
    };
    let groups = vec![of_the_task(1, vec![a_function("a", 1)])];
    let mut view = view_with(&[given], groups);

    press(&mut view, "k tab");

    let expected = [
        "to review: 1 change by 1 agent",
        "▾ task 1  make it  done: First.",
        "        given at 14:05 for lines 2-4 of src/a.rs:",
        "        make it faster, and do not touch the tests",
        "        it said:",
        "        First.",
        "        ",
        "            an indent",
        "        Last.",
        "    ▸ fn a  a.rs  1  +1",
    ];
    assert_eq!(read(&view), expected);
    let kinds = view.frame().panel.unwrap().rows;
    assert_eq!(kinds[0].is, PanelRowIs::Header);
    assert!(kinds[1..8].iter().all(|row| row.is == PanelRowIs::OfATask));
    press(&mut view, "tab");
    assert_eq!(read(&view).len(), 3);
}

/// It has neither a file nor lines, and so none are named.
#[test]
fn a_task_given_at_no_code_names_no_file() {
    let given = WireTask {
        file: String::new(),
        lines: (0, 0),
        ..done(1, "show it", "There.")
    };
    let mut view = view_with(&[given], vec![]);

    press(&mut view, "tab");

    let read = read(&view);
    assert_eq!(read[1], "▾ task 1  show it  done: There.");
    assert_eq!(read[2], "        given at 14:05:");
}

/// The window has about 120 columns when it opens, and the core cuts the words at 8 KiB.
#[test]
fn long_titles_and_words_are_cut_and_wrapped() {
    let words = format!("{}{}", "several words ".repeat(300), "x".repeat(250));
    let title = "t".repeat(64);
    let mut view = view_with(&[done(20, &title, &words)], vec![]);
    let width = |row: &String| row.chars().count();

    assert!(width(&read(&view)[1]) <= 115, "{:?}", read(&view));
    assert!(read(&view)[1].contains("done: several words"));
    view.take(Input::Resize { rows: 100 });
    press(&mut view, "tab");

    let read = read(&view);
    assert!(read[2..].iter().all(|row| width(row) <= 115), "{read:?}");
    let shown: String = read[4..].concat();
    assert_eq!(shown.matches("several").count(), 300);
    assert_eq!(shown.matches('x').count(), 250);
}

/// Each of these characters takes two columns, so half as many fit.
#[test]
fn wide_characters_are_cut_and_wrapped_at_the_same_width() {
    let words = "時計".repeat(60);
    let mut view = view_with(&[done(1, &words, &words)], vec![]);
    press(&mut view, "tab");

    let wide = |row: &String| row.matches(['時', '計']).count();
    let shown: Vec<usize> = read(&view)[1..].iter().map(wide).collect();

    // The header has 18 of the title and 25 of the words. The lines below it have 50 each: the instruction and the words.
    assert_eq!(shown, [18 + 25, 0, 50, 50, 20, 0, 50, 50, 20]);
}

#[test]
fn a_row_by_two_sessions_is_in_no_task() {
    let both = WireReviewGroup {
        by: vec![agent(1, "claude-code"), agent(11, "task 1  go")],
        rows: vec![a_function("a", 1)],
        task: None,
    };
    let view = view_with(&[working(1, "go")], vec![both]);

    assert_eq!(
        read(&view)[1..],
        [
            "▸ ✦ task 1  go  working since 14:05    s stops it",
            "▾ sessions 1 and 11",
            "    ▸ fn a  a.rs  1  +1",
        ]
    );
}

/// The core keeps the last 20 tasks, and what they changed for longer.
#[test]
fn the_changes_of_a_task_that_the_core_does_not_keep_name_it() {
    let view = view_with(
        &[],
        vec![WireReviewGroup {
            task: None,
            ..of_the_task(1, vec![a_function("a", 1)])
        }],
    );

    assert_eq!(read(&view)[1], "▾ session 11  task 1  a title  14:05");
}

#[test]
fn the_most_tasks_at_once() {
    let tasks: Vec<WireTask> = (1..=24).map(|number| working(number, "go")).collect();
    let mut view = view_with(&tasks, vec![]);
    assert!(at_the_cursor(&view).starts_with("▸ ✦ task 24 "));

    for _ in 0..23 {
        press(&mut view, "j");
    }

    assert!(at_the_cursor(&view).starts_with("▸ ✦ task 1 "));
    press(&mut view, "q");
    assert!(view.frame().status.ends_with("✦ 24 at work"));
}

// --- What is told while it is open -----------------------------------------------------------------

#[test]
fn a_push_moves_no_row_and_keeps_the_cursor() {
    let rows = (1..=40).map(|line| a_function(&format!("f{line}"), line));
    let groups = vec![of_the_task(1, rows.collect())];
    let mut view = view_with(&[working(1, "go")], groups);
    press(&mut view, "k tab ctrl-d ctrl-d j j");
    let before = view.frame().panel.unwrap();
    let on = at_the_cursor(&view);

    let words = "one\ntwo\nthree\nfour";
    view.take(told(&[done(1, "go", words), working(2, "more")]));

    let after = view.frame().panel.unwrap();
    assert_eq!(after.cursor, before.cursor);
    assert_eq!(at_the_cursor(&view), on);
    assert_eq!(after.rows, before.rows);
    press(&mut view, "g");
    assert_eq!(view.next_request(), Some(Request::ToReview));
}

/// In a list that fits the window the new header is seen at once.
#[test]
fn a_new_task_is_put_on_top() {
    let mut view = view_with_one_task_at_work();

    view.take(told(&[working(1, "go"), task(2, "more")]));

    assert_eq!(read(&view)[1], "▸ ✦ task 2  more  starting    s stops it");
    assert_eq!(at_the_cursor(&view), "▸ fn a  a.rs  1  +1");
    press(&mut view, "a");
    let rows = vec![seen("a", 1)];
    assert_eq!(view.next_request(), Some(Request::Accept { rows }));
}

#[test]
fn a_task_that_ends_while_its_row_is_selected() {
    let mut view = view_with_one_task_at_work();

    view.take(told(&[done(1, "go", "It is done.")]));

    assert_eq!(read(&view)[1], "▸ task 1  go  done: It is done.");
    assert_eq!(at_the_cursor(&view), "▸ fn a  a.rs  1  +1");
}

/// Another window has forgotten it, or 20 others came after it. It stays where it is until the list is read again.
#[test]
fn a_task_that_is_not_kept_any_more_says_so() {
    let mut view = view_with(&[done(1, "one", ""), done(2, "two", "")], vec![]);

    view.take(told(&[done(2, "two", "")]));
    let expected = [
        "nothing to review",
        "▸ task 2  two  done",
        "▸ task 1  one  forgotten",
    ];
    assert_eq!(read(&view), expected);

    press(&mut view, "j a");
    assert_eq!(view.next_request(), None);
    assert_eq!(read(&view), expected[..2]);
}

// --- Stopping --------------------------------------------------------------------------------------

#[test]
fn s_stops_the_task_and_its_rows_stay() {
    let mut view = view_with_one_task_at_work();

    press(&mut view, "k s");

    assert!(!is_asking(&view));
    assert_eq!(view.next_request(), Some(Request::StopTask { task: 1 }));
    view.take(answered(Answer::TaskStopping));
    let stopped = WireTask {
        state: "stopped".to_string(),
        ..task(1, "go")
    };
    view.take(told(&[stopped]));
    assert_eq!(read(&view)[1], "▸ task 1  go  stopped");
    assert_eq!(read(&view)[2], "    ▸ fn a  a.rs  1  +1");
    press(&mut view, "s");
    assert_eq!(view.next_request(), None);
}

#[test]
fn s_elsewhere_does_nothing() {
    let mut view = view_with_one_task_at_work();
    let before = view.frame();

    for keys in ["s", "j s", "j s", "space s"] {
        press(&mut view, keys);
        assert_eq!(view.next_request(), None, "{keys}");
    }

    assert_eq!(view.frame(), before_with_the_cursor_of(&view, before));
}

/// `frame` with the cursor of the panel where it is in `view` now.
fn before_with_the_cursor_of(view: &View, mut frame: Frame) -> Frame {
    if let Some(panel) = &mut frame.panel {
        panel.cursor = row_of_the_cursor(view);
    }
    frame
}

#[test]
fn a_stop_that_is_refused_says_why() {
    let mut view = view_with(&[working(1, "go")], vec![]);
    press(&mut view, "s");
    view.next_request().unwrap();

    view.take(refused("no_such_task"));

    assert!(view.frame().status.starts_with("no."));
}

// --- Forgetting ------------------------------------------------------------------------------------

#[test]
fn a_task_with_no_rows_is_forgotten_after_a_yes() {
    for key in ["a", "x"] {
        let tasks = [done(1, "one", ""), done(2, "two", "")];
        let mut view = view_with(&tasks, vec![]);

        press(&mut view, key);
        assert_eq!(view.frame().status, "forget task 2? y/n");
        press(&mut view, "n");
        assert_eq!(view.next_request(), None);
        press(&mut view, key);
        press(&mut view, "y");
        assert_eq!(view.next_request(), Some(Request::ForgetTask { task: 2 }));
        view.take(answered(Answer::TaskForgotten));
        assert_eq!(read(&view), ["nothing to review", "▸ task 1  one  done"]);

        // What was on its way when the core forgot it.
        view.take(told(&tasks));
        view.take(told(&tasks[..1]));
        assert_eq!(read(&view).len(), 2);

        press(&mut view, key);
        press(&mut view, "y");
        assert_eq!(view.next_request(), Some(Request::ForgetTask { task: 1 }));
        view.take(refused("no_such_task"));
        assert_eq!(read(&view), ["nothing here"]);
    }
}

/// The wheel scrolls while the question is open, and takes the cursor along to another task. That one stays.
#[test]
fn the_wheel_behind_the_question_changes_nothing_of_what_is_forgotten() {
    let tasks: Vec<WireTask> = (1..=20).map(|number| done(number, "go", "")).collect();
    let mut view = view_with(&tasks, vec![]);
    view.take(Input::Resize { rows: 8 });
    press(&mut view, "a");
    assert_eq!(view.frame().status, "forget task 20? y/n");

    view.take(Input::Wheel { rows: 5 });
    assert_eq!(at_the_cursor(&view), "▸ task 15  go  done");
    press(&mut view, "y");
    assert_eq!(view.next_request(), Some(Request::ForgetTask { task: 20 }));
    view.take(answered(Answer::TaskForgotten));

    assert_eq!(at_the_cursor(&view), "▸ task 15  go  done");
    press(&mut view, "k k k k k k");
    assert_eq!(at_the_cursor(&view), "▸ task 19  go  done");
}

#[test]
fn a_task_at_work_is_not_forgotten() {
    for key in ["a", "x"] {
        let mut view = view_with(&[working(1, "go")], vec![]);
        press(&mut view, key);
        assert_eq!(view.next_request(), None);
        assert!(view.frame().status.starts_with("the task is still working"));
        assert_eq!(read(&view).len(), 2);
    }
}

#[test]
fn a_key_on_the_header_of_a_task_with_rows_asks_about_them() {
    let mut view = view_with_one_task_at_work();

    press(&mut view, "k x");
    assert_eq!(view.frame().status, "reject 1 change of task 1? y/n");
    press(&mut view, "escape a");
    assert_eq!(view.frame().status, "accept 1 change of task 1? y/n");
    press(&mut view, "y");
    let rows = vec![seen("a", 1)];
    assert_eq!(
        view.next_request(),
        Some(Request::Accept { rows: rows.clone() })
    );
    view.take(accepted(rows));

    assert_eq!(
        at_the_cursor(&view),
        "▸ ✦ task 1  go  working since 14:05    s stops it"
    );
    assert_eq!(read(&view)[0], "to review: 1 change by 1 agent");
}

/// Each `a` is pressed before the one in front of it was answered. The last words of the task are lost with it, so that is
/// asked first.
#[test]
fn an_a_held_down_ends_at_a_question() {
    let groups = vec![of_the_task(1, vec![a_function("a", 1)])];
    let mut view = view_with(&[done(2, "two", ""), done(1, "one", "")], groups);
    press(&mut view, "a a a");
    view.next_request().unwrap();

    view.take(accepted(vec![seen("a", 1)]));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.frame().status, "forget task 1? y/n");
    assert_eq!(at_the_cursor(&view), "▸ task 1  one  done");
    assert_eq!(read(&view).len(), 3);
}

/// The person has pressed `q`, so the next key is for the code. The `s` would stop the task.
#[test]
fn a_q_behind_the_last_a_closes_the_panel() {
    let groups = vec![of_the_task(1, vec![a_function("a", 1)])];
    let mut view = view_with(&[working(1, "one")], groups);
    press(&mut view, "a q");
    view.next_request().unwrap();
    view.take(accepted(vec![seen("a", 1)]));

    press(&mut view, "s");

    assert_eq!(view.next_request(), None);
    assert_eq!(view.frame().panel, None);
}

// --- Beginning a line to type ----------------------------------------------------------------------

/// A line that is typed is never taken for keys of the panel: the `a` of `make` accepts nothing, the `u` of `use` takes
/// nothing back, and the `s` stops no task.
#[test]
fn what_begins_a_line_closes_the_panel_first() {
    for (keys, begun_with) in [
        ("space t", ""),
        ("space q", ""),
        ("space a", ""),
        ("space f", ""),
        ("space n", "src/"),
        ("space s s", ""),
        ("space s p", ""),
        ("/", ""),
        (":", ""),
    ] {
        for (letters, typed) in [("m a k e", "make"), ("u s e", "use")] {
            let mut view = view_with_one_task_at_work();

            press(&mut view, "k");
            press(&mut view, keys);
            press(&mut view, letters);

            let asked = view.next_request();
            let is_harmless = matches!(
                asked,
                None | Some(Request::DefinitionAt { .. } | Request::LookAtTheDisk)
            );
            assert!(is_harmless, "{keys} {letters}: {asked:?}");
            view.take(answered(Answer::Looking));
            let asked = view.next_request();
            let is_harmless = matches!(asked, None | Some(Request::Find { .. }));
            assert!(is_harmless, "{keys} {letters}: {asked:?}");
            assert_eq!(view.frame().panel, None, "{keys}");
            let line = format!("{begun_with}{typed}");
            assert_eq!(view.frame().prompt, Some(line), "{keys}");
        }
    }
}

// --- With a core -----------------------------------------------------------------------------------

/// The desk after a task was given for `now`, whose agent changed it, with the panel open.
fn desk_with_a_task_at_work() -> Desk {
    with_a_task_at_work(Desk::on_version_a())
}

/// `desk`, which is on version A, after the same.
fn with_a_task_at_work(desk: Desk) -> Desk {
    let mut desk = desk.at(IN_NOW);
    desk.press("space t g o enter");
    // The first session of the core, whose changes `agent_replaces` makes.
    assert_eq!(desk.core.task_agents.connects(0), SessionNumber::FIRST);
    desk.core.task_agents.calls(0, "nodes");
    desk.core.agent_replaces(A_PATH, NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    desk.press("space r");
    desk
}

#[test]
fn a_task_from_its_instruction_to_its_end() {
    let desk = Desk::on_version_a();
    // A program that ends at once can be `stopped` before anybody is told that it is `stopping`.
    desk.core.task_agents.programs.run_on_when_stopped();
    let mut desk = with_a_task_at_work(desk);
    let shows = |view: &View, text: &str| read(view)[1].contains(text);
    assert!(
        read(&desk.view)[2].contains("fn now"),
        "{:?}",
        read(&desk.view)
    );

    desk.core.task_agents.calls(0, "replace_node");
    desk.take_pushes_until(|view| shows(view, "working since 00:00: replace_node"));
    desk.press("k s");
    desk.take_pushes_until(|view| shows(view, "▸ ✦ task 1  go  stopping"));
    desk.core.task_agents.programs.ends(0);
    desk.take_pushes_until(|view| shows(view, "▸ task 1  go  stopped"));

    desk.press("j a");
    assert_eq!(desk.view.frame().panel.unwrap().title, "nothing to review");
    assert!(shows(&desk.view, "task 1"));
    desk.press("a y");
    assert_eq!(read(&desk.view), ["nothing here"]);
}

/// The core is the same, so its tasks are too.
#[test]
fn another_connection_to_the_same_core_has_the_same_tasks() {
    let mut desk = desk_with_a_task_at_work();
    let before = read(&desk.view);

    desk.lose_the_connection();
    assert!(read(&desk.view)[1].ends_with("forgotten"));
    desk.connect_again();
    desk.take_pushes_until(|view| read(view)[1].contains("working"));

    assert_eq!(read(&desk.view)[1..], before[1..]);
}

/// Task 1 of another core is another task: no key on the old header is for it.
#[test]
fn a_new_core_does_not_have_the_tasks() {
    let mut view = view_with(&[done(1, "one", "")], vec![]);
    view.take(Input::LinkClosed);
    assert_eq!(read(&view)[1], "▸ task 1  one  forgotten");
    view.take(Input::LinkOpened);
    let another = WireTask {
        given_at: FIVE_PAST_TWO + 60,
        ..working(1, "one")
    };
    view.take(told(&[another]));

    assert_eq!(
        read(&view)[1..],
        [
            "▸ ✦ task 1  one  working since 14:06    s stops it",
            "▸ task 1  one  forgotten",
        ]
    );
    assert_eq!(row_of_the_cursor(&view), Some(1));
}
