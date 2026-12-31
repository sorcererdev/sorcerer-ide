//! The panel of the versions of a definition. What the core says is made by hand where the moment of it matters, or what
//! is in it: the core's own tests say what is in a history. One test goes the whole way.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireHistory, WireLineIs, WireTextNow, WireVersion,
    WireVersionLine, WireWas,
};
use sorcerer_ide_view::frame::{Panel, PanelRowIs};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::local_time::LocalTime;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, change, pushed, refused_by_an_older_core, typed};
use support::{Chance, Desk, block, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";
const ONE: &str = "fn one() {\n    1;\n}\n";

/// 14:05:00 on 2026-12-29, in UTC.
const NOW: u64 = 1_798_553_100;
const DAY: u64 = 24 * 60 * 60;

fn view_of_one() -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)])
}

fn panel(view: &View) -> Panel {
    view.frame().panel.expect("a panel is open")
}

fn has_the_panel(view: &View) -> bool {
    view.context("panel") == Some("history")
}

/// The rows of the panel, without the blanks before them.
fn rows(view: &View) -> Vec<String> {
    let rows = panel(view).rows.into_iter();
    rows.map(|row| row.text.trim_start().to_string()).collect()
}

fn version(number: usize) -> WireVersion {
    WireVersion {
        id: format!("v{number}"),
        at: NOW,
        by: Some("Ann".to_string()),
        how: "saved".to_string(),
        changed: Some((number, 1)),
        was: None,
        guess: false,
        gone: false,
    }
}

/// `fn one` with these versions, the newest first.
fn history_of(versions: Vec<WireVersion>) -> WireHistory {
    WireHistory {
        file: "src/a.rs".to_string(),
        name: "one".to_string(),
        kind: "function".to_string(),
        asked_at: NOW,
        now: None,
        versions,
        more: false,
        why: None,
    }
}

fn says(history: WireHistory) -> Input {
    answered(Answer::History(Box::new(history)))
}

fn line(is: WireLineIs, text: &str) -> WireVersionLine {
    WireVersionLine {
        is,
        text: text.to_string(),
    }
}

/// The lines of a version that put `10;` in the place of `1;`.
fn lines_of_a_version() -> Input {
    let lines = vec![
        line(WireLineIs::Same, "fn one() {"),
        line(WireLineIs::Gone, "    1;"),
        line(WireLineIs::New, "    10;"),
        line(WireLineIs::Same, "}"),
    ];
    answered(Answer::VersionLines { lines, more: 0 })
}

/// A view with the panel open on so many versions.
fn view_with_versions(count: usize) -> View {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request().unwrap();
    view.take(says(history_of((1..=count).map(version).collect())));
    view
}

// --- The whole way ---

#[test]
fn space_h_shows_the_versions_of_the_definition_at_the_cursor() {
    let mut desk = Desk::on_version_a();
    desk.core.has_the_held_files_kept();
    desk.press("G k space h");

    let shown = panel(&desk.view);
    assert!(shown.title.starts_with("history of "), "{}", shown.title);
    assert!(
        shown.title.ends_with(" in fixed_clock.rs: 1 version"),
        "{}",
        shown.title
    );
    assert_eq!(
        rows(&desk.view),
        ["▸ today 00:00  there when the history began"]
    );

    desk.press("tab");
    let rows = rows(&desk.view);
    assert!(rows.len() > 1, "{rows:?}");
    assert!(rows[1].contains("fn "), "{rows:?}");
}

// --- Opening and closing ---

#[test]
fn it_opens_at_once_and_says_that_it_reads() {
    let mut view = view_of_one();
    press(&mut view, "j space h");

    assert_eq!(panel(&view).title, "history: reading…");
    assert_eq!(view.frame().cursor, None);
    assert_eq!(view.frame().rows, []);
    let asked = view.next_request();
    let Some(Request::History {
        document,
        block,
        byte,
        most,
        ..
    }) = asked
    else {
        panic!("{asked:?}");
    };
    assert_eq!((document.as_str(), block, byte, most), ("main", 1, 11, 100));
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_row_says_when_and_who_and_how_and_how_much() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    let of_an_agent = WireVersion {
        by: Some("claude-code".to_string()),
        how: "by an agent".to_string(),
        changed: Some((2, 1)),
        ..version(1)
    };
    let from_elsewhere = WireVersion {
        at: NOW - DAY,
        was: Some(WireWas {
            file: "src/b.rs".to_string(),
            name: "uno".to_string(),
        }),
        guess: true,
        ..version(2)
    };
    let by_nobody = WireVersion {
        by: None,
        how: "found on the disk".to_string(),
        changed: None,
        gone: true,
        at: NOW - DAY,
        ..version(3)
    };
    let now = Some(WireTextNow {
        unsaved: true,
        changed: Some((1, 0)),
    });
    view.take(says(WireHistory {
        now,
        ..history_of(vec![of_an_agent, from_elsewhere, by_nobody])
    }));

    assert_eq!(panel(&view).title, "history of one in a.rs: 3 versions");
    assert_eq!(
        rows(&view),
        [
            "now  not saved yet  +1 -0",
            "▸ today 14:05      claude-code  by an agent  +2 -1",
            "▸ yesterday 14:05  Ann          saved  +2 -1  was uno in b.rs  a guess",
            "▸ yesterday 14:05               found on the disk  deleted",
        ]
    );
    assert_eq!(panel(&view).cursor, Some(1));
}

#[test]
fn times_are_today_yesterday_and_then_a_date() {
    let mapping = built_in("vim").unwrap();
    let colors = Box::new(sorcerer_ide_view::color::colors::NoColors);
    // The person's clock is ten hours ahead: it is five minutes past midnight, on the 30th.
    let ahead = LocalTime::east_of_utc(|_| 10 * 60 * 60);
    let mut view = View::opening(None, colors, mapping).with_local_time(ahead);
    view.take(support::document(vec![block(1, ONE)]));
    view.take(Input::Resize { rows: 20 });
    press(&mut view, "space h");
    view.next_request();

    let at = |at| WireVersion { at, ..version(1) };
    let times = [NOW, NOW - 6 * 60, NOW - DAY, NOW - 2 * DAY, NOW - 365 * DAY];
    view.take(says(history_of(times.map(at).to_vec())));

    let rows = rows(&view);
    let whens = rows.iter().map(|row| row[4..].split("  ").next().unwrap());
    assert_eq!(
        whens.collect::<Vec<_>>(),
        [
            "today 00:05",
            "yesterday 23:59",
            "yesterday 00:05",
            "12-28 00:05",
            "2025-12-30 00:05",
        ]
    );
}

#[test]
fn no_key_of_the_code_does_anything_while_it_is_open() {
    let mut view = view_with_versions(2);
    let before = (view.selections().to_vec(), view.blocks().to_vec());

    press(&mut view, "x d d i a p o u l w enter > >");
    view.take(Input::Click(Pointer { row: 2, column: 3 }));
    view.take(Input::Drag(Pointer { row: 3, column: 1 }));

    assert_eq!(view.next_request(), None);
    assert!(has_the_panel(&view));
    assert_eq!((view.selections().to_vec(), view.blocks().to_vec()), before);
}

#[test]
fn closing_it_leaves_the_cursor_and_the_rows_where_they_were() {
    let text = "a line\n".repeat(60);
    for close in ["q", "escape", "space h"] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &text)]);
        press(&mut view, "G k k ctrl-u");
        let before = view.frame();
        press(&mut view, "space h");
        view.next_request();
        view.take(says(history_of((1..=40).map(version).collect())));
        press(&mut view, "G ctrl-u j");

        press(&mut view, close);

        assert_eq!(view.frame(), before, "{close}");
    }
}

#[test]
fn a_mapping_with_no_layer_for_it_does_not_open_it() {
    let toml = "name = \"mine\"\n[[layer]]\nkeys.\"h\" = \"history\"\n";
    let mut view = view_of_blocks_with_mapping(toml, vec![block(1, ONE)]);

    press(&mut view, "h");

    assert_eq!(view.next_request(), None);
    assert!(!has_the_panel(&view));
    assert_eq!(
        view.frame().status,
        "the mapping has no layer with `panel == history`, so no key would close the panel"
    );
}

/// There is nothing to ask about.
#[test]
fn it_does_not_open_in_an_empty_document() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    press(&mut view, "space h");
    assert!(!has_the_panel(&view));
    assert_eq!(view.next_request(), None);
}

// --- Answers that come late ---

#[test]
fn an_answer_that_comes_after_it_was_closed_opens_and_changes_nothing() {
    let mut view = view_of_one();
    let before = view.frame();
    press(&mut view, "space h");
    view.next_request().unwrap();
    press(&mut view, "q");

    view.take(says(history_of(vec![version(1)])));

    assert_eq!(view.frame(), before);
    assert!(view.settled());
}

/// The person closed the panel, went on, and opened it at another place. The first answer is not for that one, which asks
/// for itself once the core is free.
#[test]
fn an_answer_for_another_opening_changes_nothing() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request().unwrap();
    press(&mut view, "q j space h");
    assert_eq!(view.next_request(), None);

    view.take(says(history_of(vec![version(1)])));

    assert_eq!(panel(&view).title, "history: reading…");
    let Some(Request::History { byte, .. }) = view.next_request() else {
        panic!("the second opening asks for its own versions");
    };
    assert_eq!(byte, 11);
    view.take(says(history_of(vec![version(1), version(2)])));
    assert_eq!(rows(&view).len(), 2);
}

/// Nothing is asked for a panel that was closed before its question went out.
#[test]
fn a_question_that_was_not_sent_goes_with_the_panel() {
    let mut view = view_of_one();
    press(&mut view, "space h q");
    assert_eq!(view.next_request(), None);
}

/// The panel asks behind what was typed, which a person wants to see first.
#[test]
fn an_edit_goes_out_before_the_question() {
    let mut view = view_of_one();
    press(&mut view, "x space h");
    let first = view.next_request();
    assert!(
        matches!(first, Some(Request::TypeInBlocks { .. })),
        "{first:?}"
    );
    assert!(
        !has_the_panel(&view),
        "it waits for the text that it is about"
    );

    view.take(typed(vec![change(1, 0, "")]));

    assert!(has_the_panel(&view));
    let Some(Request::History { last_change, .. }) = view.next_request() else {
        panic!("the panel asks once the edit is made");
    };
    assert_eq!(last_change, 1);
}

/// While the answer is on its way a person closes the panel and types on. No key is lost, and nothing waits but the
/// request for the edit.
#[test]
fn a_key_for_the_code_is_taken_while_the_answer_is_awaited() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request().unwrap();

    press(&mut view, "q j x");
    assert_eq!(view.selections()[0].head().byte, 11);
    assert_eq!(view.next_request(), None, "one request at a time");

    view.take(says(history_of(vec![version(1)])));
    let next = view.next_request();
    assert!(
        matches!(next, Some(Request::TypeInBlocks { .. })),
        "{next:?}"
    );
}

#[test]
fn keys_pressed_ahead_of_the_answers_are_for_the_rows_that_come() {
    let mut view = view_of_one();
    press(&mut view, "space h j tab");
    view.next_request().unwrap();
    assert_eq!(rows(&view), Vec::<String>::new());

    view.take(says(history_of(vec![version(1), version(2), version(3)])));

    assert_eq!(panel(&view).cursor, Some(1));
    let asked = view.next_request();
    let wanted = Request::VersionLines {
        version: "v2".to_string(),
    };
    assert_eq!(asked, Some(wanted));
}

// --- The text of a version ---

#[test]
fn tab_shows_the_whole_text_with_what_changed_and_closes_the_row_before() {
    let mut view = view_with_versions(3);
    press(&mut view, "tab");
    assert_eq!(rows(&view)[1], "reading…");
    view.next_request().unwrap();
    view.take(lines_of_a_version());

    let shown = panel(&view);
    let below: Vec<(&str, PanelRowIs)> = shown.rows[1..5]
        .iter()
        .map(|row| (row.text.as_str(), row.is))
        .collect();
    assert_eq!(
        below,
        [
            ("      fn one() {", PanelRowIs::SameLine),
            ("    -     1;", PanelRowIs::OldLine),
            ("    +     10;", PanelRowIs::NewLine),
            ("      }", PanelRowIs::SameLine),
        ]
    );
    assert!(rows(&view)[0].starts_with('▾'));

    press(&mut view, "j tab");
    view.next_request().unwrap();
    view.take(lines_of_a_version());
    let rows_now = rows(&view);
    assert!(rows_now[0].starts_with('▸') && rows_now[1].starts_with('▾'));
    assert_eq!(rows_now.len(), 3 + 4);

    press(&mut view, "tab");
    assert_eq!(rows(&view).len(), 3);
    assert_eq!(panel(&view).cursor, Some(1));
}

/// A person reads a long version with `ctrl-d`. The row that a key acts on stays in sight, over the first line.
#[test]
fn a_long_version_is_read_by_half_windows() {
    let mut view = view_with_versions(2);
    press(&mut view, "tab");
    view.next_request().unwrap();
    let lines = (1..=100).map(|number| line(WireLineIs::New, &format!("line {number}")));
    view.take(answered(Answer::VersionLines {
        lines: lines.collect(),
        more: 7,
    }));

    press(&mut view, "ctrl-d");
    let shown = rows(&view);
    assert!(shown[0].starts_with("▾ today"), "{}", shown[0]);
    assert_eq!(shown[1], "+ line 10");
    assert_eq!(panel(&view).cursor, Some(0));

    press(&mut view, "G k tab tab");
    view.take(Input::Wheel { rows: 500 });
    view.next_request();
    view.take(lines_of_a_version());
    assert!(panel(&view).cursor.is_some());
}

#[test]
fn it_says_how_many_lines_are_left_out() {
    let mut view = view_with_versions(1);
    press(&mut view, "tab");
    view.next_request().unwrap();
    view.take(answered(Answer::VersionLines {
        lines: vec![line(WireLineIs::Same, "\tone")],
        more: 7,
    }));
    assert_eq!(rows(&view)[1..], ["one", "and 7 more lines"]);
}

/// A line of a million characters, and one of characters that take two columns each and are three bytes long.
#[test]
fn a_wide_row_is_cut_to_the_window() {
    let mut view = view_with_versions(1);
    view.take(Input::Width { columns: 20 });
    press(&mut view, "tab");
    view.next_request().unwrap();
    let lines = vec![
        line(WireLineIs::New, &"x".repeat(1_000_000)),
        line(WireLineIs::New, &"漢".repeat(50)),
        line(WireLineIs::Same, "short"),
    ];
    view.take(answered(Answer::VersionLines { lines, more: 0 }));

    let shown = panel(&view);
    assert_eq!(shown.rows[1].text, format!("    + {}…", "x".repeat(13)));
    assert_eq!(shown.rows[2].text, format!("    + {}…", "漢".repeat(6)));
    assert_eq!(shown.rows[3].text, "      short");
    assert_eq!(shown.title.chars().count(), 20);
}

#[test]
fn a_version_that_the_core_does_not_give_says_why() {
    let mut desk = Desk::on_version_a();
    desk.core.has_the_held_files_kept();
    desk.press("space h");
    press(&mut desk.view, "tab");

    desk.refuse_what_is_asked("no_such_version", "There is no such version.");

    assert_eq!(rows(&desk.view)[1], "There is no such version.");
    assert!(desk.view.settled());
}

// --- The list ---

#[test]
fn a_save_meanwhile_moves_no_row() {
    let mut view = view_with_versions(3);
    press(&mut view, "j");
    let before = panel(&view);

    view.take(pushed(change(1, 0, "// ")));
    view.take(Input::FromCore(Message::Push(Push::FileSaved {
        document: "main".to_string(),
        file: "src/a.rs".to_string(),
        version: support::by_hand::version(1),
        author: "person".to_string(),
    })));

    assert_eq!(panel(&view), before);
    assert_eq!(view.next_request(), None);
}

#[test]
fn it_is_read_again_only_when_a_person_asks_and_the_cursor_stays_on_its_version() {
    let mut view = view_with_versions(3);
    view.take(pushed(change(1, 0, "// ")));
    press(&mut view, "j tab");
    view.next_request().unwrap();
    view.take(lines_of_a_version());

    press(&mut view, "g r");
    let Some(Request::History {
        last_change, byte, ..
    }) = view.next_request()
    else {
        panic!("the versions are read again");
    };
    assert_eq!((last_change, byte), (1, 0), "of the text as it is now");
    let with_a_new_one = (0..=3).map(version).collect();
    view.take(says(history_of(with_a_new_one)));

    let rows = rows(&view);
    assert_eq!(rows.len(), 4 + 4);
    assert_eq!(panel(&view).cursor, Some(2));
    assert!(rows[2].starts_with('▾'), "{rows:?}");
}

#[test]
fn the_last_row_asks_for_older_ones() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request().unwrap();
    let first: Vec<_> = (1..=100).map(version).collect();
    view.take(says(WireHistory {
        more: true,
        ..history_of(first)
    }));
    assert_eq!(
        panel(&view).title,
        "history of one in a.rs: the newest 100 versions"
    );
    press(&mut view, "G");
    assert_eq!(view.next_request(), None);

    press(&mut view, "j");
    let asked = view.next_request();
    assert!(
        matches!(asked, Some(Request::History { most: 1_000, .. })),
        "{asked:?}"
    );
    view.take(says(WireHistory {
        more: true,
        ..history_of((1..=1_000).map(version).collect())
    }));

    let shown = panel(&view);
    let at_the_cursor = &shown.rows[shown.cursor.unwrap()].text;
    assert!(at_the_cursor.ends_with("+101 -1"), "{at_the_cursor}");

    press(&mut view, "G j");
    assert_eq!(view.next_request(), None, "the core gives no more");
}

#[test]
fn g_g_goes_to_the_newest_version_and_shows_what_is_above_it() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    view.take(says(WireHistory {
        now: Some(WireTextNow {
            unsaved: false,
            changed: None,
        }),
        ..history_of((1..=60).map(version).collect())
    }));
    press(&mut view, "G g g");
    assert_eq!(rows(&view)[0], "now  not in the history yet");
    assert_eq!(panel(&view).cursor, Some(1));
}

#[test]
fn the_wheel_has_its_turn_and_takes_the_cursor_along() {
    let mut view = view_with_versions(60);
    view.take(Input::Wheel { rows: 5 });
    let shown = panel(&view);
    assert_eq!(shown.cursor, Some(0));
    assert!(shown.rows[0].text.ends_with("+6 -1"));
}

// --- Where there is nothing to show ---

#[test]
fn with_no_history_the_title_says_why() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    view.take(says(WireHistory {
        why: Some("Git ignores the file, so nothing of it is kept".to_string()),
        ..history_of(Vec::new())
    }));

    let shown = panel(&view);
    assert_eq!(
        shown.title,
        "history of one in a.rs: Git ignores the file, so nothing of it is kept"
    );
    assert_eq!((shown.rows.len(), shown.cursor), (0, None));
    press(&mut view, "j k tab G g g ctrl-d ctrl-u");
    assert_eq!(view.next_request(), None);
    assert!(has_the_panel(&view));
}

/// The reason may not hold any more, whether it came as an answer or as a refusal.
#[test]
fn a_reason_goes_while_it_is_read_again() {
    let said_why = says(WireHistory {
        why: Some("it is in use just now".to_string()),
        ..history_of(Vec::new())
    });
    for answer in [said_why, refused_by_an_older_core("history")] {
        let mut view = view_of_one();
        press(&mut view, "space h");
        view.next_request();
        view.take(answer);
        assert_ne!(panel(&view).title, "history: reading…");

        press(&mut view, "g r");

        assert_eq!(panel(&view).title, "history: reading…");
        view.next_request();
        view.take(says(history_of(vec![version(1)])));
        assert_eq!(panel(&view).title, "history of one in a.rs: 1 version");
    }
}

#[test]
fn an_older_core_is_said_in_words_for_a_person() {
    let mut view = view_of_one();
    press(&mut view, "space h j tab");
    view.next_request();

    view.take(refused_by_an_older_core("history"));

    assert_eq!(
        panel(&view).title,
        "history: the core is older than this window and cannot do that: restart it"
    );
    assert_eq!(view.next_request(), None, "it is not asked again by itself");
    press(&mut view, "q");
    assert!(!has_the_panel(&view));
}

#[test]
fn it_stays_open_when_the_connection_closes_and_is_read_again_behind_another() {
    let mut desk = Desk::on_version_a();
    desk.core.has_the_held_files_kept();
    desk.press_with_the_reply_held("space h");
    desk.lose_the_connection();
    assert_eq!(panel(&desk.view).title, "history: the core did not answer");

    desk.connect_again();
    desk.press("g r");
    assert_eq!(rows(&desk.view).len(), 1);

    desk.lose_the_connection();
    assert_eq!(rows(&desk.view).len(), 1, "what was read stays");
    desk.press("tab");
    assert_eq!(rows(&desk.view)[1], "the core did not answer");
    desk.press("q");
    assert!(!has_the_panel(&desk.view));
}

// --- What begins something else ---

#[test]
fn what_begins_a_line_to_type_closes_it_first() {
    for keys in ["/", ":", "space f"] {
        let mut view = view_with_versions(1);
        press(&mut view, keys);
        assert!(!has_the_panel(&view), "{keys}");
        assert_eq!(view.context("prompt"), Some("open"), "{keys}");
    }
}

#[test]
fn the_two_other_panels_take_its_place() {
    let mut desk = Desk::on_version_a();
    for (keys, value) in [("space e", "tree"), ("space r", "review")] {
        desk.press("space h");
        assert!(has_the_panel(&desk.view));
        desk.press(keys);
        assert_eq!(desk.view.context("panel"), Some(value));
        desk.press("q");
        assert_eq!(desk.view.context("panel"), Some("closed"));
    }
}

// --- By chance ---

const KEYS: [&str; 11] = [
    "j", "j", "k", "tab", "tab", "ctrl-d", "ctrl-u", "G", "g g", "g r", "wheel",
];

/// At one view all is pressed before any answer, at the other the core answers each key. Both show the same in the end, and
/// a row that a key acts on is always in sight.
#[test]
fn what_is_pressed_ahead_of_the_answers_does_what_it_does_behind_them() {
    for seed in 0..200 {
        let mut chance = Chance(seed);
        let count = 1 + chance.below(130);
        let (mut ahead, mut patient) = (view_of_one(), view_of_one());
        press(&mut ahead, "space h");
        press(&mut patient, "space h");
        answer_all(&mut patient, count);
        let mut pressed = Vec::new();
        for _ in 0..20 {
            let key = KEYS[chance.below(KEYS.len())];
            pressed.push(key);
            give(&mut ahead, key);
            give(&mut patient, key);
            answer_all(&mut patient, count);
            let shown = panel(&patient);
            let cursor = shown.cursor.expect("a version has the cursor");
            let text = shown.rows[cursor].text.trim_start().to_string();
            assert!(
                text.starts_with('▸') || text.starts_with('▾'),
                "seed {seed} {pressed:?}: {text}"
            );
        }
        answer_all(&mut ahead, count);
        assert_eq!(ahead.frame(), patient.frame(), "seed {seed} {pressed:?}");
    }
}

fn give(view: &mut View, key: &str) {
    match key {
        "wheel" => view.take(Input::Wheel { rows: 7 }),
        keys => press(view, keys),
    }
}

/// Answers as a core does that has `count` versions of the definition, number 3 of 30 lines and each other of 4.
fn answer_all(view: &mut View, count: usize) {
    while let Some(request) = view.next_request() {
        view.take(match request {
            Request::History { most, .. } => says(WireHistory {
                more: count > most,
                ..history_of((1..=count.min(most)).map(version).collect())
            }),
            Request::VersionLines { version } if version == "v3" => {
                let lines = vec![line(WireLineIs::New, "a line"); 30];
                answered(Answer::VersionLines { lines, more: 0 })
            }
            Request::VersionLines { .. } => lines_of_a_version(),
            other => panic!("{other:?}"),
        });
    }
    assert!(view.settled());
}

/// The answer that no core gives leaves the panel as it is, and says so.
#[test]
fn another_answer_than_was_asked_for_is_said() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    view.take(Input::FromCore(Message::Reply(Reply::Ok(Answer::Files(
        Vec::new(),
    )))));
    assert_eq!(
        panel(&view).title,
        "history: the core did not say what the versions are"
    );
}
