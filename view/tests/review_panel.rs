//! The panel of what agents changed: what it shows, what its keys do, and that no other key reaches the code behind it.
//!
//! In version A of `fixed_clock.rs` the function `at` is on lines 28 to 31 with its comment, and `now` on 35 to 37.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireAgent, WireBlock, WireHunk, WireReviewGroup, WireReviewRow,
    WireRowIs, WireRowRefused, WireRowSeen,
};
use sorcerer_ide_view::frame::{Panel, PanelRowIs};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::local_time::LocalTime;
use sorcerer_ide_view::view::View;
use support::by_hand::{
    answered, change, lost, pushed, refusal, refused, replacing, turned, typed,
};
use support::{
    A_PATH, Clipboard, Desk, SYSTEM_CLOCK_PATH, VERSION_A, block, press, run,
    view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const FN_NOW: &str = "fn now(&self) -> SystemTime {";
const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";

const NOW_WITH_A_NOTE: &str =
    "fn now(&self) -> SystemTime {\n        // a note\n        self.time\n    }";
const AT_WITH_A_NOTE: &str =
    "pub fn at(time: SystemTime) -> Self {\n        // a note\n        Self { time }\n    }";

const CHANGED_SINCE: &str = "the code changed since: g reads it again";

/// 14:05 on 12-29 of 1970, UTC, and its day.
const FIVE_PAST_TWO: u64 = 362 * 86_400 + 14 * 3_600 + 5 * 60;

// --- What the core says, by hand -------------------------------------------------------------------

fn agent(session: u64, client: Option<&str>, of_this_run: bool) -> WireAgent {
    WireAgent {
        session,
        client: client.map(str::to_string),
        first_change: FIVE_PAST_TWO,
        of_this_run,
    }
}

fn hunk(number: u64, first_line: usize, old: &[&str], new: &[&str]) -> WireHunk {
    let lines = |lines: &[&str]| lines.iter().map(|line| format!("{line}\n")).collect();
    WireHunk {
        number,
        first_line,
        new: lines(new),
        old: lines(old),
        seen: format!("hunk {number}"),
    }
}

fn row(file: &str, what: WireRowIs, lines: (usize, usize), hunks: Vec<WireHunk>) -> WireReviewRow {
    let seen = format!("{file} {lines:?}");
    WireReviewRow {
        file: file.to_string(),
        change: 1,
        what,
        lines,
        hunks,
        seen,
    }
}

fn definition(word: &str, name: &str) -> WireRowIs {
    WireRowIs::Definition {
        word: word.to_string(),
        name: name.to_string(),
    }
}

/// The function `name` of `src/a.rs` with one new line, `line`.
fn a_function(name: &str, line: usize) -> WireReviewRow {
    let hunks = vec![hunk(line as u64, line, &[], &["new"])];
    row("src/a.rs", definition("fn", name), (line, line), hunks)
}

fn group(by: Vec<WireAgent>, rows: Vec<WireReviewRow>) -> WireReviewGroup {
    WireReviewGroup {
        by,
        rows,
        task: None,
    }
}

/// The list of the design.
fn the_list_of_the_design() -> Vec<WireReviewGroup> {
    let now = hunk(1, 36, &["        self.time"], &["        a", "        b"]);
    let at = hunk(
        2,
        29,
        &["    pub fn at(time: SystemTime) -> Self {"],
        &["    pub fn at(instant: SystemTime) -> Self {"],
    );
    let of_the_struct = hunk(3, 7, &["old", "older"], &["new", "newer"]);
    vec![
        group(
            vec![agent(2, Some("claude-code 2.1.337"), true)],
            vec![
                row(A_PATH, definition("fn", "now"), (35, 38), vec![now]),
                row(A_PATH, definition("fn", "at"), (28, 31), vec![at]),
                row(
                    "src/platform/ports/timer.rs",
                    WireRowIs::NewFile,
                    (1, 40),
                    vec![hunk(1, 1, &[], &["line"; 40])],
                ),
                row(
                    "Cargo.toml",
                    WireRowIs::RestOfFile,
                    (12, 13),
                    vec![hunk(1, 12, &["a"], &["b"])],
                ),
            ],
        ),
        group(
            vec![
                agent(1, Some("claude-code 2.1.337"), true),
                agent(2, None, true),
            ],
            vec![row(
                A_PATH,
                definition("struct", "FixedClock"),
                (7, 25),
                vec![of_the_struct],
            )],
        ),
    ]
}

/// The functions `a`, `b` and `c` of `src/a.rs`, by session 1.
fn three_functions() -> Vec<WireReviewGroup> {
    let rows = vec![a_function("a", 1), a_function("b", 2), a_function("c", 3)];
    vec![group(vec![agent(1, None, true)], rows)]
}

fn seen(name: &str, line: usize) -> WireRowSeen {
    a_function(name, line).as_seen()
}

/// A view of a block of three lines with the panel open on `groups`.
fn view_with(groups: Vec<WireReviewGroup>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\nb\nc\n")]);
    open_the_panel(&mut view, groups);
    view
}

fn open_the_panel(view: &mut View, groups: Vec<WireReviewGroup>) {
    press(view, "space r");
    assert_eq!(view.next_request(), Some(Request::ToReview));
    view.take(answered(Answer::ToReview { groups }));
}

fn accepted(done: Vec<WireRowSeen>, changed: Vec<WireRowSeen>) -> Input {
    answered(Answer::Accepted { done, changed })
}

fn told(file: &str, change: u64, lines: &[(usize, usize)]) -> Input {
    Input::FromCore(Message::Push(Push::ToReview {
        file: file.to_string(),
        change,
        lines: lines.to_vec(),
        taken_out: vec![],
    }))
}

fn accept(rows: Vec<WireRowSeen>) -> Option<Request> {
    Some(Request::Accept { rows })
}

fn reject(rows: Vec<WireRowSeen>) -> Option<Request> {
    let document = "main".to_string();
    Some(Request::Reject { document, rows })
}

// --- What the panel shows --------------------------------------------------------------------------

fn panel(view: &View) -> Panel {
    view.frame().panel.expect("the panel is open")
}

/// The title and the rows, as a person reads them.
fn read(view: &View) -> Vec<String> {
    let Panel { title, rows, .. } = panel(view);
    let rows = rows.into_iter().map(|row| row.text);
    std::iter::once(title).chain(rows).collect()
}

/// What the cursor is on, without the blanks around it.
fn at_the_cursor(view: &View) -> String {
    let panel = panel(view);
    let row = &panel.rows[panel.cursor.expect("there is a row")];
    row.text.trim().to_string()
}

fn has_the_panel(view: &View) -> bool {
    view.context("panel") == Some("review")
}

fn is_asking(view: &View) -> bool {
    view.context("prompt") == Some("question")
}

#[test]
fn the_panel_has_the_changes_by_the_agents_that_made_them() {
    let mut view = view_with(the_list_of_the_design());
    press(&mut view, "j tab");

    let expected = [
        "to review: 5 changes by 2 agents",
        "▾ session 2  claude-code  14:05",
        "    ▸ fn now                fixed_clock.rs               35-38  +2 -1",
        "    ▾ fn at                 fixed_clock.rs               28-31  +1 -1",
        "        29 -     pub fn at(time: SystemTime) -> Self {",
        "        29 +     pub fn at(instant: SystemTime) -> Self {",
        "    ▸ new file              src/platform/ports/timer.rs         +40",
        "    ▸ the rest of the file  Cargo.toml                   12-13  +1 -1",
        "▾ sessions 1 and 2",
        "    ▸ struct FixedClock     fixed_clock.rs               7-25   +2 -2",
    ];
    assert_eq!(read(&view), expected);
    let panel = panel(&view);
    assert_eq!(panel.cursor, Some(2));
    let kinds: Vec<PanelRowIs> = panel.rows.iter().map(|row| row.is).collect();
    assert_eq!(
        kinds[..5],
        [
            PanelRowIs::Header,
            PanelRowIs::Change,
            PanelRowIs::Change,
            PanelRowIs::OldLine,
            PanelRowIs::NewLine,
        ]
    );
}

#[test]
fn the_panel_is_over_the_whole_window() {
    let view = view_with(three_functions());

    let frame = view.frame();
    assert_eq!((frame.rows, frame.cursor), (vec![], None));
    assert_eq!(frame.status, "main  1 block");
}

#[test]
fn files_deleted_and_renamed_say_so_with_their_paths() {
    let from = "src/old.rs".to_string();
    let rows = vec![
        row(
            "src/gone.rs",
            WireRowIs::DeletedFile,
            (1, 2),
            vec![hunk(1, 1, &["a", "b"], &[])],
        ),
        row("src/new.rs", WireRowIs::Renamed { from }, (1, 9), vec![]),
    ];
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);

    let expected = [
        "to review: 2 changes by 1 agent",
        "▾ session 1  14:05",
        "    ▸ deleted file             src/gone.rs    -2",
        "      renamed from src/old.rs  src/new.rs",
    ];
    assert_eq!(read(&view), expected);
    press(&mut view, "j tab");
    assert_eq!(read(&view), expected);
}

/// The numbers of the sessions begin again with each run of the core.
#[test]
fn an_agent_of_an_earlier_run_is_named_with_its_day() {
    let heading_of = |by: Vec<WireAgent>| {
        let view = view_with(vec![group(by, vec![a_function("a", 1)])]);
        read(&view)[1].clone()
    };
    let earlier = agent(1, None, false);

    assert_eq!(
        heading_of(vec![earlier.clone()]),
        "▾ session 1 of 12-29 14:05"
    );
    let named = agent(1, Some("codex 3"), false);
    assert_eq!(heading_of(vec![named]), "▾ session 1 of 12-29 14:05  codex");
    assert_eq!(
        heading_of(vec![earlier, agent(1, None, true)]),
        "▾ session 1 of 12-29 14:05 and session 1"
    );
    let three = [1, 2, 4].map(|session| agent(session, None, true)).to_vec();
    assert_eq!(heading_of(three), "▾ sessions 1, 2 and 4");
}

#[test]
fn the_time_is_that_of_the_place_where_the_person_is() {
    let blocks = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\n")]);
    let mut view = blocks.with_local_time(LocalTime::east_of_utc(|_| 11 * 3_600));
    open_the_panel(
        &mut view,
        vec![
            group(vec![agent(1, None, false)], vec![a_function("a", 1)]),
            group(vec![agent(1, None, true)], vec![a_function("b", 2)]),
        ],
    );

    assert_eq!(read(&view)[1], "▾ session 1 of 12-30 01:05");
    assert_eq!(read(&view)[3], "▾ session 1  01:05");
}

#[test]
fn with_nothing_to_review_it_says_so_and_no_key_does_anything() {
    let mut view = view_with(vec![]);
    assert_eq!(read(&view), ["nothing here"]);
    assert_eq!(panel(&view).cursor, None);

    for key in ["j", "k", "tab", "a", "x", "enter", "ctrl-d", "ctrl-u"] {
        press(&mut view, key);
        assert_eq!(view.next_request(), None, "{key}");
        assert_eq!(read(&view), ["nothing here"], "{key}");
    }
    press(&mut view, "q");
    assert_eq!(view.frame().panel, None);
}

/// Two files with one name could not be told apart by it.
#[test]
fn a_file_has_its_path_where_another_has_its_name() {
    let of = |file: &str| {
        row(
            file,
            WireRowIs::RestOfFile,
            (4, 4),
            vec![hunk(1, 4, &[], &["a"])],
        )
    };
    let rows = vec![of("src/a/mod.rs"), of("src/b/mod.rs"), of("src/c.rs")];
    let view = view_with(vec![group(vec![agent(1, None, true)], rows)]);

    let read = read(&view);
    assert!(read[2].contains("src/a/mod.rs"), "{read:?}");
    assert!(read[3].contains("src/b/mod.rs"), "{read:?}");
    assert!(read[4].contains("  c.rs"), "{read:?}");
}

/// The window has about 120 columns when it opens.
#[test]
fn long_names_are_cut_so_that_the_counts_are_seen() {
    let name = format!("the_first{}the_last", "_and".repeat(30));
    let file = format!("src/{}/{}.rs", "folder_".repeat(9), "file_".repeat(20));
    let hunks = vec![hunk(1, 99_999, &["a"; 1_000], &["b"; 1_000])];
    let long = row(
        &file,
        definition("function", &name),
        (99_999, 100_998),
        hunks,
    );
    let view = view_with(vec![group(vec![agent(1, None, true)], vec![long])]);

    let row = &read(&view)[2];
    assert!(row.contains("function the_f"), "{row}");
    assert!(row.contains("the_last"), "{row}");
    assert!(row.ends_with("+1000 -1000"), "{row}");
    assert!(row.chars().count() <= 110, "{row}");
}

#[test]
fn a_tab_and_a_line_end_of_the_code_are_no_part_of_a_row() {
    let mut line = hunk(1, 5, &[], &[]);
    line.new = vec!["\tone\r\n".to_string(), "two".to_string()];
    let rows = vec![row("a.go", WireRowIs::RestOfFile, (5, 6), vec![line])];
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);

    press(&mut view, "tab");

    assert_eq!(read(&view)[3..], ["        5 +     one", "        6 + two"]);
}

// --- Going over the rows ---------------------------------------------------------------------------

#[test]
fn the_cursor_begins_on_the_first_change_and_goes_by_row() {
    let mut view = view_with(three_functions());
    assert!(at_the_cursor(&view).starts_with("▸ fn a"));

    press(&mut view, "j tab j");
    assert!(at_the_cursor(&view).starts_with("▸ fn c"));
    press(&mut view, "j");
    assert!(at_the_cursor(&view).starts_with("▸ fn c"));
    press(&mut view, "k");
    assert!(at_the_cursor(&view).starts_with("▾ fn b"));
    press(&mut view, "k k k");
    assert!(at_the_cursor(&view).starts_with("▾ session 1"));
}

#[test]
fn tab_on_a_header_closes_its_rows() {
    let mut view = view_with(the_list_of_the_design());
    press(&mut view, "k tab");

    let expected = [
        "to review: 5 changes by 2 agents",
        "▸ session 2  claude-code  14:05",
        "▾ sessions 1 and 2",
        "    ▸ struct FixedClock     fixed_clock.rs               7-25   +2 -2",
    ];
    assert_eq!(read(&view), expected);
    press(&mut view, "j");
    assert_eq!(at_the_cursor(&view), "▾ sessions 1 and 2");
    press(&mut view, "k tab");
    assert_eq!(read(&view).len(), 8);
}

#[test]
fn the_cursor_stays_in_sight_among_hundreds_of_rows_in_a_small_window() {
    let rows = (1..=300).map(|line| a_function(&format!("f{line}"), line));
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows.collect())]);

    for height in [20, 5, 3, 2] {
        view.take(Input::Resize { rows: height });
        for step in 0..299 {
            press(&mut view, "j");
            let shown = panel(&view);
            assert!(shown.rows.len() < height, "{height}, {step}");
            assert!(shown.cursor.is_some(), "{height}, {step}");
        }
        assert!(at_the_cursor(&view).starts_with("▸ fn f300 "), "{height}");
        press(&mut view, "k");
        assert!(at_the_cursor(&view).starts_with("▸ fn f299 "), "{height}");
        for _ in 0..298 {
            press(&mut view, "k");
        }
        assert!(at_the_cursor(&view).starts_with("▸ fn f1 "), "{height}");
        press(&mut view, "k j");
    }
    for height in [1, 0] {
        view.take(Input::Resize { rows: height });
        assert_eq!(panel(&view).rows, []);
    }
    view.take(Input::Resize { rows: 20 });
    assert!(at_the_cursor(&view).starts_with("▸ fn f1 "));
}

/// The row stands at the top while its lines go by under it, so a person sees what they read.
#[test]
fn the_lines_of_a_long_row_are_read_by_half_windows_and_by_the_wheel() {
    let lines: Vec<String> = (1..=100).map(|line| format!("line {line}")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let long = row(
        "src/long.rs",
        WireRowIs::NewFile,
        (1, 100),
        vec![hunk(1, 1, &[], &lines)],
    );
    let rows = vec![long, a_function("a", 1)];
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);
    press(&mut view, "tab");
    assert!(at_the_cursor(&view).starts_with("▾ new file"));

    let mut read_so_far = read(&view);
    for _ in 0..12 {
        press(&mut view, "ctrl-d");
        read_so_far.extend(read(&view));
        if !at_the_cursor(&view).starts_with("▸ fn a") {
            assert!(at_the_cursor(&view).starts_with("▾ new file"));
        }
    }
    for line in &lines {
        let ends_with_it = |row: &String| row.ends_with(&format!("+ {line}"));
        assert!(read_so_far.iter().any(ends_with_it), "{line} is never seen");
    }
    assert!(at_the_cursor(&view).starts_with("▸ fn a"));

    view.take(Input::Wheel { rows: -50 });
    assert!(at_the_cursor(&view).starts_with("▾ new file"));
    for _ in 0..12 {
        press(&mut view, "ctrl-u");
    }
    assert!(at_the_cursor(&view).starts_with("▾ session 1"));
}

#[test]
fn the_list_of_keys_leaves_the_cursor_in_sight() {
    let rows = (1..=30).map(|line| a_function(&format!("f{line}"), line));
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows.collect())]);
    for _ in 0..15 {
        press(&mut view, "j");
    }
    run(&mut view, "show_keys");

    let frame = view.frame();
    let keys: Vec<String> = frame
        .keys
        .unwrap()
        .into_iter()
        .map(|hint| hint.keys)
        .collect();
    assert_eq!(
        keys,
        [
            "j",
            "k",
            "tab",
            "a",
            "x",
            "s",
            "enter",
            "g",
            "q",
            "u",
            "ctrl-r",
            "ctrl-d",
            "ctrl-u",
            "space t",
            "space q",
            "space a",
            "space f",
            "space n",
            "space s s",
            "space p",
            "space v",
            "ctrl-h",
            "ctrl-l",
            "space s p",
            "/",
            ":",
            "space x",
            "wheel"
        ]
    );
    assert_eq!(frame.panel.unwrap().rows.len() + 1 + frame.key_rows, 20);
    assert!(at_the_cursor(&view).starts_with("▸ fn f16 "));
}

// --- Accept and reject -----------------------------------------------------------------------------

/// The answer to the first one comes after both keys. Each acts on the row that the person saw it go to.
#[test]
fn a_a_typed_fast_accepts_two_rows_as_they_were_read() {
    let mut view = view_with(three_functions());
    press(&mut view, "a a");

    assert_eq!(view.next_request(), accept(vec![seen("a", 1)]));
    assert_eq!(view.next_request(), None);
    view.take(accepted(vec![seen("a", 1)], vec![]));
    assert_eq!(view.next_request(), accept(vec![seen("b", 2)]));
    view.take(accepted(vec![seen("b", 2)], vec![]));

    assert_eq!(view.next_request(), None);
    assert_eq!(read(&view)[0], "to review: 1 change by 1 agent");
    assert!(at_the_cursor(&view).starts_with("▸ fn c"));
}

/// An agent changed the end of `at` first and then its beginning, so the upper of its two places has the later number.
#[test]
fn a_row_with_a_later_place_above_an_earlier_one_goes_too() {
    let with_the_low_note =
        "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n        // low\n    }";
    let with_both =
        with_the_low_note.replace("{\n        Self", "{\n        // high\n        Self");
    for key in ["a", "x"] {
        let mut desk = Desk::on_version_a();
        desk.core.agent_replaces(A_PATH, FN_AT, with_the_low_note);
        desk.core.agent_replaces(A_PATH, FN_AT, &with_both);
        desk.take_all_that_is_told();
        desk.press("space r");
        assert!(at_the_cursor(&desk.view).ends_with("+2"), "{key}");

        desk.press(key);
        desk.take_all_that_is_told();

        assert_eq!(read(&desk.view), ["nothing here"], "{key}");
    }
}

/// The `a` was for the row behind the one that changed. On that one it is not sent, and on none it was not meant for.
#[test]
fn a_row_that_changed_since_is_marked_and_the_keys_behind_it_are_let_go() {
    let mut view = view_with(three_functions());
    press(&mut view, "a j x");
    assert_eq!(view.next_request(), accept(vec![seen("a", 1)]));

    view.take(accepted(vec![], vec![seen("a", 1)]));

    assert_eq!(view.next_request(), None);
    assert_eq!(
        at_the_cursor(&view),
        "▸ fn a  a.rs  changed: g reads it again"
    );
    assert_eq!(panel(&view).rows[1].is, PanelRowIs::ChangedSince);
    press(&mut view, "a");
    assert_eq!(view.next_request(), None);
    assert_eq!(
        view.status(),
        "this one changed since it was read: g reads it again"
    );
    press(&mut view, "x");
    assert_eq!(view.next_request(), None);
    press(&mut view, "j a");
    assert_eq!(view.next_request(), accept(vec![seen("b", 2)]));
}

#[test]
fn a_header_goes_with_its_last_row_and_the_cursor_to_the_next_change() {
    let rows = |name, line| vec![a_function(name, line)];
    let groups = vec![
        group(vec![agent(1, None, true)], rows("a", 1)),
        group(vec![agent(2, None, true)], rows("b", 2)),
    ];
    let mut view = view_with(groups);
    press(&mut view, "a");
    view.next_request();
    view.take(accepted(vec![seen("a", 1)], vec![]));

    assert_eq!(
        read(&view)[..2],
        ["to review: 1 change by 1 agent", "▾ session 2  14:05"]
    );
    assert!(at_the_cursor(&view).starts_with("▸ fn b"));
    press(&mut view, "a");
    view.next_request();
    view.take(accepted(vec![seen("b", 2)], vec![]));
    assert_eq!(read(&view), ["nothing here"]);
}

#[test]
fn a_key_on_a_header_asks_and_takes_every_row_below_it() {
    for (key, word, asked) in [
        (
            "a",
            "accept",
            accept as fn(Vec<WireRowSeen>) -> Option<Request>,
        ),
        ("x", "reject", reject),
    ] {
        let mut view = view_with(three_functions());
        press(&mut view, "k");
        press(&mut view, key);
        assert_eq!(view.status(), format!("{word} 3 changes of session 1? y/n"));
        assert_eq!(view.next_request(), None);

        press(&mut view, "y");

        let all = vec![seen("a", 1), seen("b", 2), seen("c", 3)];
        assert_eq!(view.next_request(), asked(all));
        assert!(!is_asking(&view));
        assert!(has_the_panel(&view));
    }
}

#[test]
fn a_question_about_rows_says_how_many_new_files_would_be_deleted() {
    let mut view = view_with(the_list_of_the_design());
    press(&mut view, "k x");
    assert_eq!(
        view.status(),
        "reject 4 changes of session 2, deleting 1 new file? y/n"
    );
}

/// Those that changed are not what the person has read, so they are no part of what is asked.
#[test]
fn a_header_leaves_out_the_rows_that_changed() {
    let mut view = view_with(three_functions());
    press(&mut view, "a");
    view.next_request();
    view.take(accepted(vec![], vec![seen("a", 1)]));

    press(&mut view, "k a");
    assert_eq!(view.status(), "accept 2 changes of session 1? y/n");
    press(&mut view, "y");
    let both = vec![seen("b", 2), seen("c", 3)];
    assert_eq!(view.next_request(), accept(both));
}

#[test]
fn a_new_file_is_deleted_only_after_a_yes() {
    let new = || {
        let hunks = vec![hunk(1, 1, &[], &["line"; 40])];
        row("src/x.rs", WireRowIs::NewFile, (1, 40), hunks)
    };
    let mut view = view_with(vec![group(vec![agent(1, None, true)], vec![new()])]);
    press(&mut view, "x");
    assert_eq!(view.status(), "delete src/x.rs, 40 lines? y/n");

    for key in ["n", "x", "a", "enter", "q", "escape", "space", "u"] {
        press(&mut view, key);
        assert_eq!(view.next_request(), None, "{key}");
        assert!(!is_asking(&view), "{key}");
        assert!(has_the_panel(&view), "{key}");
        press(&mut view, "x");
    }
    press(&mut view, "y");
    assert_eq!(view.next_request(), reject(vec![new().as_seen()]));

    let mut view = view_with(vec![group(vec![agent(1, None, true)], vec![new()])]);
    press(&mut view, "a");
    assert_eq!(view.next_request(), accept(vec![new().as_seen()]));
}

/// The second `x` comes to a new file and asks about it. Nobody had seen that when the `y` was pressed.
#[test]
fn a_y_pressed_before_its_question_is_shown_deletes_nothing() {
    let mut desk = Desk::on_version_a();
    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.core.agent_makes_a_file("src/z_new.rs", "fn z() {}\n");
    desk.take_all_that_is_told();
    desk.press("space r");
    let rejects = |desk: &Desk| {
        let asked = desk.link.requests_seen().into_iter();
        let rejects = asked.filter(|request| matches!(request, Request::Reject { .. }));
        rejects.count()
    };

    desk.press_with_the_reply_held("x x y");
    desk.let_the_reply_come();

    assert_eq!(desk.view.status(), "delete src/z_new.rs, 1 line? y/n");
    assert_eq!(rejects(&desk), 1);
    desk.press("y");
    assert_eq!(rejects(&desk), 2);
    assert_eq!(panel(&desk.view).rows, []);
}

/// After a `y` the `x y` typed on would delete the next new file with no question seen. The wheel goes with the keys.
#[test]
fn what_is_pressed_behind_a_yes_answers_no_other_question() {
    let new = |file: &str| {
        let hunks = vec![hunk(1, 1, &[], &["line"])];
        row(file, WireRowIs::NewFile, (1, 1), hunks)
    };
    let (one, two) = (new("src/one.rs"), new("src/two.rs"));
    let rows = vec![one.clone(), two.clone()];
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);
    press(&mut view, "j x y");
    assert_eq!(view.next_request(), reject(vec![two.as_seen()]));
    press(&mut view, "x");
    view.take(Input::Wheel { rows: 1 });
    press(&mut view, "y");
    view.take(answered(Answer::Rejected {
        done: vec![two.as_seen()],
        changed: vec![],
        refused: vec![],
        group: None,
        changes: vec![],
    }));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "delete src/one.rs, 1 line? y/n");
}

/// The wheel takes the cursor along. The second `a` was pressed before it, so it is for the row the cursor was to go to.
#[test]
fn the_wheel_takes_its_turn_behind_the_keys_pressed_before_it() {
    let rows: Vec<_> = (1..=60)
        .map(|line| a_function(&format!("f{line}"), line))
        .collect();
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);
    press(&mut view, "a a");
    view.take(Input::Wheel { rows: 10 });
    press(&mut view, "a");

    assert_eq!(view.next_request(), accept(vec![seen("f1", 1)]));
    view.take(accepted(vec![seen("f1", 1)], vec![]));
    assert_eq!(view.next_request(), accept(vec![seen("f2", 2)]));
    view.take(accepted(vec![seen("f2", 2)], vec![]));
    // The window begins on line 10 of the list, below the header and the functions 3 to 11.
    assert_eq!(view.next_request(), accept(vec![seen("f12", 12)]));
}

#[test]
fn a_row_that_cannot_be_turned_back_says_why_and_stays() {
    let from = "src/old.rs".to_string();
    let renamed = row("src/new.rs", WireRowIs::Renamed { from }, (1, 9), vec![]);
    let seen = renamed.as_seen();
    let mut view = view_with(vec![group(vec![agent(1, None, true)], vec![renamed])]);
    press(&mut view, "x j");
    assert_eq!(view.next_request(), reject(vec![seen.clone()]));

    view.take(answered(Answer::Rejected {
        done: vec![],
        changed: vec![],
        refused: vec![WireRowRefused {
            row: seen.clone(),
            refusal: refusal("exists", "src/old.rs is there."),
        }],
        group: None,
        changes: vec![],
    }));

    assert_eq!(view.status(), "src/old.rs is there.");
    assert!(at_the_cursor(&view).starts_with("renamed from"));
    press(&mut view, "x");
    assert_eq!(view.next_request(), reject(vec![seen]));
}

/// The keys in line were for the panel. In the code an `x` takes a character out.
#[test]
fn what_is_refused_leaves_the_rows_and_lets_the_keys_in_line_go() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\nb\n")]);
    press(&mut view, "space r x x");
    assert_eq!(view.next_request(), Some(Request::ToReview));
    view.take(refused("busy"));
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "no.");
    assert!(!has_the_panel(&view));

    let mut view = view_with(three_functions());
    press(&mut view, "x x");
    view.next_request();
    view.take(refused("not_now"));
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "no.");
    assert_eq!(read(&view).len(), 5);
}

/// What is pressed before anybody has read the list is for no row of it, and not for the code.
#[test]
fn keys_pressed_before_the_list_is_there_do_nothing() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\nb\n")]);
    press(&mut view, "space r a x d d");
    view.next_request();
    let groups = three_functions();
    view.take(answered(Answer::ToReview { groups }));

    assert_eq!(view.next_request(), None);
    assert_eq!(read(&view).len(), 5);
}

// --- No key reaches the code -----------------------------------------------------------------------

#[test]
fn no_other_key_does_anything_and_the_panel_stays() {
    let keys = [
        "i",
        "o",
        "d d",
        "p",
        "P",
        "D",
        "C",
        "c c",
        "v",
        "V",
        ".",
        "n",
        "N",
        "space x",
        "space X",
        "space z",
        "space d",
        "space w",
        "space space",
        "escape",
        "backspace",
        "cmd-v",
        "cmd-x",
        "3",
        "0",
        "G",
        "g g",
        "] c",
        "f12",
        "Y",
        "> >",
        "h",
        "l",
    ];
    let mut desk = desk_with_two_notes();
    desk.clipboard = Clipboard::holding("pasted");
    desk.press("space r");
    let (before, code) = (panel(&desk.view), desk.text());

    for keys in keys {
        desk.press(keys);
        desk.view.take(Input::Click(Pointer { row: 3, column: 5 }));
        desk.view.take(Input::Composed("é".to_string()));
        desk.let_the_reply_come();

        assert_eq!(panel(&desk.view).rows, before.rows, "{keys}");
        assert_eq!(desk.text(), code, "{keys}");
        assert_eq!(desk.view.context("prompt"), Some("closed"), "{keys}");
        assert_eq!(desk.view.context("mode"), Some("normal"), "{keys}");
    }
    desk.press("q");
    assert_eq!(desk.text(), code);
    assert!(!has_the_panel(&desk.view));
}

/// A person's own mapping may bind what it likes for the panel, or open it while they type.
#[test]
fn a_mapping_cannot_change_the_code_from_the_panel() {
    let toml = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert"
keys."ctrl-t" = "review"
[[layer]]
when = "panel == review"
keys."d" = "delete_back"
keys."i" = "insert_text no"
keys."p" = "paste after"
"#;
    let mut desk = Desk::with_mapping(toml, VERSION_A);
    desk.clipboard = Clipboard::holding("pasted");
    desk.press("G i ctrl-t");
    assert!(has_the_panel(&desk.view));

    desk.press("d i p z");
    desk.view.take(Input::Composing("´".to_string()));
    desk.view.take(Input::Composed("é".to_string()));
    desk.let_the_reply_come();

    assert_eq!(desk.text(), VERSION_A);
    assert_eq!(desk.view.frame().composition, None);
    desk.press("q z");
    assert_ne!(desk.text(), VERSION_A);
    assert_eq!(desk.view.context("mode"), Some("insert"));
}

/// No key would do anything in the panel, not even close it. One that names only the closed panel is no better.
#[test]
fn a_mapping_with_no_layer_for_the_panel_does_not_open_it_and_says_why() {
    let of_the_code = [
        "[[layer]]\n",
        "[[layer]]\nwhen = \"panel == closed\"\n",
        "[[layer]]\nwhen = \"panel != review\"\n",
    ];
    for layer in of_the_code {
        let toml = format!("name = \"mine\"\n{layer}keys.\"r\" = \"review\"\n");
        let mut view = view_of_blocks_with_mapping(&toml, vec![block(1, "one\n")]);

        press(&mut view, "r");

        assert_eq!(view.next_request(), None, "{layer}");
        assert!(!has_the_panel(&view), "{layer}");
        assert_eq!(
            view.frame().status,
            "the mapping has no layer with `panel == review`, so no key would close the panel"
        );
    }
}

#[test]
fn what_is_selected_stays_as_it_was_behind_the_panel() {
    let mut desk = Desk::on_version_a();
    desk.press("j v j w");
    let (covered, before) = (desk.view.covered(), desk.view.frame());

    desk.press("space r j k q");

    assert_eq!(desk.view.covered(), covered);
    assert_eq!(desk.view.frame(), before);
}

// --- The code changed since ------------------------------------------------------------------------

#[test]
fn a_change_told_of_while_the_panel_is_open_changes_its_title_and_no_row() {
    let mut view = view_with(three_functions());
    let before = read(&view);
    view.take(told("src/a.rs", 1, &[(1, 3)]));
    assert_eq!(read(&view), before);

    view.take(told("src/a.rs", 2, &[(1, 4)]));

    let title = format!("to review: 3 changes by 1 agent    {CHANGED_SINCE}");
    assert_eq!(read(&view)[0], title);
    assert_eq!(read(&view)[1..], before[1..]);

    press(&mut view, "g");
    assert_eq!(view.next_request(), Some(Request::ToReview));
    assert_eq!(read(&view)[0], title);
    let groups = three_functions();
    view.take(answered(Answer::ToReview { groups }));
    assert_eq!(read(&view), before);

    view.take(told("src/other.rs", 1, &[(1, 1)]));
    assert_eq!(read(&view)[0], title);
}

/// The rows of a new list are others. What is open and the cursor stay where the same row is there.
#[test]
fn g_keeps_the_place_and_what_is_open() {
    let mut view = view_with(three_functions());
    press(&mut view, "j tab g x");
    view.next_request();
    let moved = |name: &str, number, line| {
        let hunks = vec![hunk(number, line, &[], &["new"])];
        row("src/a.rs", definition("fn", name), (line, line), hunks)
    };
    let rows = vec![moved("new", 4, 1), moved("a", 1, 2), moved("b", 2, 3)];
    let groups = vec![group(vec![agent(1, None, true)], rows)];
    view.take(answered(Answer::ToReview { groups }));

    assert!(at_the_cursor(&view).starts_with("▾ fn b"));
    assert_eq!(read(&view).len(), 6);
    assert_eq!(view.next_request(), None);
}

/// Two functions of one name in a file are two rows. Each is known again by the hunks it has, on whatever line they are.
#[test]
fn g_tells_two_functions_of_one_name_apart() {
    let new_at = |line, number| {
        let hunks = vec![hunk(number, line, &[], &["new"])];
        row("src/a.rs", definition("fn", "new"), (line, line), hunks)
    };
    let of_both = |rows| vec![group(vec![agent(1, None, true)], rows)];
    let mut view = view_with(of_both(vec![new_at(5, 1), new_at(50, 2)]));
    press(&mut view, "j tab g");
    view.next_request();
    view.take(answered(Answer::ToReview {
        groups: of_both(vec![new_at(6, 1), new_at(51, 2)]),
    }));

    let expected = [
        "to review: 2 changes by 1 agent",
        "▾ session 1  14:05",
        "    ▸ fn new  a.rs  6   +1",
        "    ▾ fn new  a.rs  51  +1",
        "        51 + new",
    ];
    assert_eq!(read(&view), expected);
    assert!(at_the_cursor(&view).starts_with("▾ fn new"));
}

/// A renamed file has no hunk to know it by. It is the same row by its path and by the one it had.
#[test]
fn g_keeps_the_place_on_a_renamed_file() {
    let from = "src/old.rs".to_string();
    let renamed = row("src/new.rs", WireRowIs::Renamed { from }, (1, 9), vec![]);
    let with = |rows| vec![group(vec![agent(1, None, true)], rows)];
    let mut view = view_with(with(vec![a_function("a", 1), renamed.clone()]));
    press(&mut view, "j g");
    view.next_request();
    let groups = with(vec![renamed, a_function("a", 1), a_function("b", 2)]);
    view.take(answered(Answer::ToReview { groups }));

    assert!(at_the_cursor(&view).starts_with("renamed from src/old.rs"));
}

/// What the person's own keys tell of is no news to them.
#[test]
fn ones_own_accept_and_reject_do_not_say_that_the_code_changed() {
    let mut desk = desk_with_two_notes();
    desk.press("space r");
    assert_eq!(read(&desk.view)[0], "to review: 2 changes by 1 agent");

    desk.press("a");
    desk.take_all_that_is_told();
    assert_eq!(read(&desk.view)[0], "to review: 1 change by 1 agent");
    desk.press("x");
    desk.take_all_that_is_told();
    assert_eq!(read(&desk.view), ["nothing here"]);
    assert_eq!(desk.text().matches("// a note").count(), 1);
}

/// The core tells once more what was in the file before it has seen that it went. An agent that makes the file again is
/// news, though the changes to it count from the first again.
#[test]
fn ones_own_delete_of_a_new_file_does_not_say_that_the_code_changed() {
    let mut desk = Desk::on_version_a();
    desk.core.agent_makes_a_file("src/z_new.rs", "fn z() {}\n");
    desk.take_all_that_is_told();
    desk.press("space r x y");
    desk.take_all_that_is_told();
    assert_eq!(read(&desk.view), ["nothing here"]);

    desk.core.agent_makes_a_file("src/z_new.rs", "fn z() {}\n");
    desk.take_all_that_is_told();

    let title = format!("nothing here    {CHANGED_SINCE}");
    assert_eq!(read(&desk.view), [title]);
}

/// The reject of `at` puts two lines back above `now`, whose row is not read again.
#[test]
fn the_rows_below_a_reject_have_the_lines_they_are_on_now() {
    let mut desk = Desk::on_version_a();
    let short = "fn at(time: SystemTime) -> Self { Self { time } }";
    desk.core
        .agent_replaces(A_PATH, FN_AT, &format!("pub {short}"));
    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    desk.press("space r j tab k");
    let before = read(&desk.view);
    assert!(before[3].contains("33-36"), "{before:?}");

    desk.press("x");
    desk.take_all_that_is_told();

    let after_the_reject = read(&desk.view);
    assert!(
        after_the_reject[2].contains("35-38"),
        "{after_the_reject:?}"
    );
    assert_eq!(after_the_reject[3], "        36 +         // a note");
    desk.press("g");
    assert_eq!(read(&desk.view), after_the_reject);
}

/// An agent changed the second row while the person read. The key on it is not done, and it says so.
#[test]
fn a_key_never_acts_on_what_the_person_has_not_read() {
    let mut desk = desk_with_two_notes();
    desk.press("space r");
    let other = NOW_WITH_A_NOTE.replace("a note", "another note");
    desk.core.agent_replaces(A_PATH, FN_NOW, &other);

    desk.press("a a");
    desk.take_all_that_is_told();

    let read = read(&desk.view);
    assert_eq!(
        read[0],
        format!("to review: 1 change by 1 agent    {CHANGED_SINCE}")
    );
    assert_eq!(
        read[2],
        "    ▸ fn now  fixed_clock.rs  changed: g reads it again"
    );
    desk.press("g tab");
    let read = self::read(&desk.view);
    assert_eq!(read[3], "        37 +         // another note");
}

// --- Undo ------------------------------------------------------------------------------------------

#[test]
fn u_in_the_panel_takes_a_reject_back_and_names_the_file() {
    let mut desk = desk_with_two_notes();
    let with_the_notes = desk.text();
    desk.press("space r x x");
    assert_eq!(desk.text(), VERSION_A);

    desk.press("u");
    assert_eq!(desk.view.status(), "undid a reject in fixed_clock.rs");
    desk.press("u");
    assert_eq!(desk.text(), with_the_notes);
    assert!(has_the_panel(&desk.view));
    desk.press("ctrl-r");
    assert_eq!(desk.view.status(), "made a reject in fixed_clock.rs again");
    desk.press("u u");
    assert_eq!(desk.view.status(), "nothing to undo.");

    desk.take_all_that_is_told();
    assert_eq!(
        read(&desk.view)[0],
        format!("nothing here    {CHANGED_SINCE}")
    );
    desk.press("g");
    assert_eq!(read(&desk.view).len(), 4);
}

/// The reject was of two files, and no block shows either.
#[test]
fn a_reject_is_one_step_and_an_undo_of_it_in_the_code_names_its_files() {
    let rows = vec![
        a_function("a", 1),
        row(
            "src/b.rs",
            WireRowIs::RestOfFile,
            (1, 1),
            vec![hunk(1, 1, &[], &["b"])],
        ),
    ];
    let seen: Vec<WireRowSeen> = rows.iter().map(WireReviewRow::as_seen).collect();
    let mut view = view_with(vec![group(vec![agent(1, None, true)], rows)]);
    press(&mut view, "k x y");
    assert_eq!(view.next_request(), reject(seen.clone()));
    view.take(answered(Answer::Rejected {
        done: seen,
        changed: vec![],
        refused: vec![],
        group: Some(1),
        changes: vec![],
    }));

    press(&mut view, "q u");
    view.next_request();
    view.take(answered(turned(vec![], &[], &[])));
    assert_eq!(view.status(), "undid a reject in a.rs and b.rs");
}

/// A change made before the panel was opened. What it did is behind the panel, so the status row says where.
#[test]
fn u_in_the_panel_says_where_another_change_was_taken_back() {
    let mut view = view_with(three_functions());
    press(&mut view, "u");
    view.next_request();
    view.take(answered(turned(vec![change(1, 0, "x")], &[], &[])));
    assert_eq!(view.status(), "undid a change in a.rs");

    press(&mut view, "q u");
    view.next_request();
    view.take(answered(turned(vec![replacing(2, (0, 1), "")], &[], &[])));
    assert_eq!(view.status(), "main  1 block");
}

/// What is typed after a reject is another change than what was typed before it.
#[test]
fn a_reject_is_no_part_of_what_is_typed_next() {
    let mut desk = desk_with_two_notes();
    let before = desk.text();
    desk.press("g g O z");
    run(&mut desk.view, "review");
    desk.let_the_reply_come();
    desk.press("x q y escape u");
    assert!(desk.text().starts_with("z\n"));
    desk.press("u u");
    assert_eq!(desk.text(), before);
}

// --- Going to the code -----------------------------------------------------------------------------

/// The block, and the line of the file, that the cursor is on.
fn place_of_the_cursor(desk: &Desk) -> (String, usize) {
    let head = desk.view.selections()[0].head();
    let mut blocks = desk.view.blocks().iter();
    let block = blocks.find(|block| block.number == head.block).unwrap();
    let line = block.lines.0 + block.text[..head.byte].matches('\n').count();
    let first = block.text.lines().next().unwrap_or_default();
    (first.trim().to_string(), line)
}

#[test]
fn enter_goes_to_the_first_line_to_review_and_what_is_typed_goes_there() {
    let mut desk = desk_with_two_notes();
    desk.press("space r j");
    press(&mut desk.view, "enter i z");
    desk.let_the_reply_come();

    assert!(!has_the_panel(&desk.view));
    assert_eq!(place_of_the_cursor(&desk).1, 37);
    assert!(
        desk.text()
            .contains("        z// a note\n        self.time")
    );
}

/// An agent put two lines above since the list was read.
#[test]
fn enter_goes_to_where_the_line_is_now() {
    let mut desk = desk_with_two_notes();
    desk.press("space r j");
    desk.core.agent_puts_above(A_PATH, FN_AT, "fn above() {}\n");

    desk.press("enter");

    let (_, line) = place_of_the_cursor(&desk);
    let text = desk.text();
    assert_eq!(text.lines().nth(line - 1), Some("        // a note"));
    assert!(line > 37, "{line}");
}

#[test]
fn enter_on_a_row_that_is_gone_marks_it_and_stays() {
    let mut desk = desk_with_two_notes();
    desk.press("space r");
    desk.core.agent_replaces(
        A_PATH,
        FN_AT,
        "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );

    press(&mut desk.view, "enter x x");
    desk.let_the_reply_come();

    assert_eq!(
        at_the_cursor(&desk.view),
        "▸ fn at   fixed_clock.rs  changed: g reads it again"
    );
    assert_eq!(desk.text().matches("// a note").count(), 1);
}

/// The wheel comes behind the `enter`, so the row that is found gone is still the one with the cursor.
#[test]
fn the_wheel_behind_an_enter_has_no_other_row_marked() {
    let rows: Vec<_> = (1..=60)
        .map(|line| a_function(&format!("f{line}"), line))
        .collect();
    let of_an_agent = |rows| vec![group(vec![agent(1, None, true)], rows)];
    let mut view = view_with(of_an_agent(rows.clone()));
    press(&mut view, "enter");
    view.next_request().unwrap();
    view.take(Input::Wheel { rows: 10 });
    let groups = of_an_agent(rows[1..].to_vec());
    view.take(answered(Answer::ToReview { groups }));

    let is_marked = |view: &View| {
        let rows = panel(view).rows.into_iter();
        let marked = rows.filter(|row| row.is == PanelRowIs::ChangedSince);
        marked.map(|row| row.text).collect::<Vec<_>>()
    };
    assert_eq!(is_marked(&view), Vec::<String>::new());
    view.take(Input::Wheel { rows: -10 });
    let marked = is_marked(&view);
    assert!(marked[0].starts_with("    ▸ fn f1 "), "{marked:?}");
    assert_eq!(marked.len(), 1);
}

#[test]
fn enter_adds_the_definition_at_the_bottom_where_no_block_shows_it() {
    let mut desk = Desk::on_nodes(&[FN_AT]);
    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    desk.press("space r enter");

    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(place_of_the_cursor(&desk), (FN_NOW.to_string(), 36));
    assert!(!has_the_panel(&desk.view));
}

#[test]
fn enter_adds_the_file_for_lines_that_are_in_no_definition() {
    let mut desk = Desk::on_version_a();
    let (before, after) = (
        "use std::time::{Duration, SystemTime};",
        "use std::time::{Duration, Instant, SystemTime};",
    );
    desk.core.agent_replaces(SYSTEM_CLOCK_PATH, before, after);
    desk.take_all_that_is_told();
    desk.press("space r enter");

    let last = &desk.view.blocks()[1];
    assert_eq!(
        (last.file.as_str(), last.kind.as_str()),
        (SYSTEM_CLOCK_PATH, "file")
    );
    let (_, line) = place_of_the_cursor(&desk);
    assert_eq!(last.text.lines().nth(line - 1), Some(after));
}

/// A block of a function is in the way of one of the whole file.
#[test]
fn enter_adds_the_smallest_node_with_the_line_where_the_file_cannot_be_added() {
    let mut desk = Desk::on_nodes(&[FN_AT]);
    desk.core.agent_replaces(
        A_PATH,
        "use std::time::SystemTime;",
        "use std::time::{Instant, SystemTime};",
    );
    desk.take_all_that_is_told();
    desk.press("space r enter");

    assert_eq!(desk.view.blocks().len(), 2);
    let (first, _) = place_of_the_cursor(&desk);
    assert_eq!(first, "use std::time::{Instant, SystemTime};");
}

#[test]
fn enter_has_nowhere_to_go_from_a_header_and_a_deleted_file() {
    let gone = row(
        "src/gone.rs",
        WireRowIs::DeletedFile,
        (1, 1),
        vec![hunk(1, 1, &["a"], &[])],
    );
    let mut view = view_with(vec![group(vec![agent(1, None, true)], vec![gone])]);
    press(&mut view, "enter");
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "src/gone.rs is deleted");
    press(&mut view, "k enter");
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "a header has no code to go to");
}

/// The `x` was for the code that the person was to go to. The panel is open still, and there it would reject.
#[test]
fn a_block_that_cannot_be_added_keeps_the_panel_open_and_lets_the_keys_go() {
    let mut view = view_with(three_functions());
    view.take(lost(1, 1));
    press(&mut view, "enter x");
    assert_eq!(view.next_request(), Some(Request::ToReview));
    let groups = three_functions();
    view.take(answered(Answer::ToReview { groups }));
    let Some(Request::NodesToAdd { file, .. }) = view.next_request() else {
        panic!("the nodes are asked for");
    };
    assert_eq!(file, "src/a.rs");

    view.take(refused("gone"));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "no.");
    assert!(has_the_panel(&view));
}

// --- The connection --------------------------------------------------------------------------------

/// With the panel gone an `x` pressed again would be for the code.
#[test]
fn the_panel_stays_when_the_connection_closes_and_its_rows_may_be_old() {
    let mut desk = desk_with_two_notes();
    desk.press("space r");
    press(&mut desk.view, "x");
    desk.lose_the_connection();

    let title = format!("to review: 2 changes by 1 agent    {CHANGED_SINCE}");
    assert_eq!(read(&desk.view)[0], title);
    let code = desk.text();
    press(&mut desk.view, "x x");
    assert_eq!(desk.view.next_request(), None);
    assert_eq!(desk.text(), code);

    desk.connect_again();
    assert!(has_the_panel(&desk.view));
    desk.press("g a");
    assert_eq!(read(&desk.view)[0], "to review: 1 change by 1 agent");
}

/// A change of the block behind the panel is taken as ever, and the panel opens over what is typed last.
#[test]
fn what_was_typed_before_goes_first_and_the_code_behind_follows() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\nb\n")]);
    press(&mut view, "x space r");
    assert!(matches!(
        view.next_request(),
        Some(Request::TypeInBlocks { .. })
    ));
    view.take(typed(vec![replacing(1, (0, 1), "")]));
    assert_eq!(view.next_request(), Some(Request::ToReview));
    let groups = three_functions();
    view.take(answered(Answer::ToReview { groups }));
    view.take(pushed(change(2, 0, "z")));

    let blocks: &[WireBlock] = view.blocks();
    assert_eq!(blocks[0].text, "z\nb\n");
    assert!(has_the_panel(&view));
}

/// A desk on version A where an agent has put a note into `at`, as line 30, and one into `now`, as line 37.
fn desk_with_two_notes() -> Desk {
    let mut desk = Desk::on_version_a();
    desk.core.agent_replaces(A_PATH, FN_AT, AT_WITH_A_NOTE);
    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    desk
}
