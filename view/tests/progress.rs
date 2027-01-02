//! What stands below a question or a task while an agent works on it: one line that says what the agent does now, or the
//! words that it writes, as its answer will stand there. The messages are made by hand.

mod support;

use sorcerer_ide::protocol::messages::{
    Message, Push, WireBlock, WireDoing, WireProgress, WireRole, WireTask,
};
use sorcerer_ide_view::doing::doing_text;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, role};
use support::{block, document_at, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

// --- What the core says, by hand -------------------------------------------------------------------

fn question(number: u64, text: &str) -> WireBlock {
    let role = WireRole {
        state: Some("at_work".to_string()),
        ..role("question")
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block(number, text)
    }
}

fn closed(block: WireBlock) -> WireBlock {
    let role = WireRole {
        closed: true,
        ..*block.role.unwrap()
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block
    }
}

fn thinks() -> WireDoing {
    WireDoing {
        is: "thinks".to_string(),
        tool: None,
        about: None,
    }
}

fn says() -> WireDoing {
    WireDoing {
        is: "says".to_string(),
        ..thinks()
    }
}

fn calls(tool: &str, about: Option<&str>) -> WireDoing {
    WireDoing {
        is: "calls".to_string(),
        tool: Some(tool.to_string()),
        about: about.map(str::to_string),
    }
}

/// Task `number`, given for block `number`, whose agent does `doing` and has said `words`.
fn task(number: u64, doing: WireDoing, words: &str) -> WireTask {
    WireTask {
        number,
        title: "why".to_string(),
        file: String::new(),
        lines: (0, 0),
        instruction: "why".to_string(),
        given_at: 0,
        state: "working".to_string(),
        tool: None,
        why: None,
        words: words.to_string(),
        doing: Some(doing),
        session: None,
        noted: true,
        in_block: Some(number),
    }
}

fn told(tasks: Vec<WireTask>) -> Input {
    Input::FromCore(Message::Push(Push::Tasks {
        working: tasks.len(),
        tasks,
    }))
}

/// What the agent of task `number` does, with `text` for its words from byte `from` on.
fn news(number: u64, doing: WireDoing, from: usize, text: &str) -> Input {
    let news = WireProgress {
        task: number,
        doing,
        from,
        text: text.to_string(),
    };
    Input::FromCore(Message::Push(Push::Progress { tasks: vec![news] }))
}

/// A window of `rows` rows over `blocks`, whose core told of `tasks`.
fn view_of(rows: usize, blocks: Vec<WireBlock>, tasks: Vec<WireTask>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    view.take(document_at(0, blocks));
    view.take(Input::Resize { rows });
    view.take(told(tasks));
    view
}

/// `count` lines, `<name> 1` and on.
fn lines(name: &str, count: usize) -> String {
    (1..=count).map(|line| format!("{name} {line}\n")).collect()
}

// --- What is shown ---------------------------------------------------------------------------------

fn text_of(row: &Row) -> String {
    match row {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Header { text, .. } | Row::Doing { text, .. } => text.clone(),
        Row::Gap => String::new(),
    }
}

fn texts(view: &View) -> Vec<String> {
    view.frame().rows.iter().map(text_of).collect()
}

/// The row of the window with the text `text`.
#[track_caller]
fn row_of(view: &View, text: &str) -> usize {
    let texts = texts(view);
    let found = texts.iter().position(|shown| shown == text);
    found.unwrap_or_else(|| panic!("no {text} in {texts:?}"))
}

/// The row of the cursor and the text there.
#[track_caller]
fn at_the_cursor(frame: &Frame) -> (usize, String) {
    let row = frame.cursor.as_ref().expect("the cursor is seen").row;
    (row, text_of(&frame.rows[row]))
}

// --- The line --------------------------------------------------------------------------------------

#[test]
fn a_line_below_the_question_says_what_the_agent_does() {
    let blocks = vec![question(1, "why\n"), block(2, "below\n")];
    let mut view = view_of(10, blocks, Vec::new());
    let with_the_line = |line: &str| {
        let rows = [
            "✦ question  at work",
            "why",
            line,
            "",
            "src/a.rs  lines 1-1",
            "below",
        ];
        rows.map(str::to_string)
    };
    assert_eq!(texts(&view), with_the_line("thinking"));

    view.take(told(vec![task(1, calls("read_node", None), "")]));
    assert_eq!(texts(&view), with_the_line("reading"));
    view.take(news(1, calls("read_node", Some("src/clock.rs")), 0, ""));
    assert_eq!(texts(&view), with_the_line("reading src/clock.rs"));
}

#[test]
fn each_tool_has_its_words() {
    let said = [
        ("nodes", "reading src/a.rs"),
        ("read_node", "reading src/a.rs"),
        ("find", "looking for src/a.rs"),
        ("search", "looking for src/a.rs"),
        ("replace_node", "changing src/a.rs"),
        ("insert_node", "changing src/a.rs"),
        ("delete_node", "changing src/a.rs"),
        ("create_file", "making src/a.rs"),
        ("delete_file", "deleting src/a.rs"),
        ("rename_file", "renaming src/a.rs"),
        ("save_file", "saving src/a.rs"),
        ("unsaved_files", "looking at what is unsaved"),
        ("blocks", "looking at the code shown"),
        ("add_blocks", "picking code to show"),
        ("remove_blocks", "taking code out"),
        ("a_new_one", "a_new_one"),
    ];
    for (tool, words) in said {
        assert_eq!(doing_text(&calls(tool, Some("src/a.rs"))), words);
    }
    assert_eq!(doing_text(&calls("find", None)), "looking for");
    assert_eq!(doing_text(&thinks()), "thinking");
}

#[test]
fn a_long_line_is_cut_at_the_last_column() {
    let file = "clock/".repeat(50);
    let at_work = task(1, calls("nodes", Some(&file)), "");
    let mut view = view_of(10, vec![question(1, "why\n")], vec![at_work]);

    view.take(Input::Width { columns: 40 });

    let line = &texts(&view)[2];
    assert!(line.starts_with("reading clock/"), "{line}");
    assert!(line.ends_with('…'), "{line}");
    assert_eq!(line.chars().count(), 40);
}

#[test]
fn only_a_block_that_an_agent_works_on_has_something_below() {
    let mut done = question(1, "why\n");
    done.role.as_mut().unwrap().state = Some("failed".to_string());
    let blocks = vec![done, block(2, "text\n")];
    let tasks = vec![task(1, says(), "Words."), task(2, thinks(), "")];
    let view = view_of(10, blocks, tasks);

    assert_eq!(
        texts(&view)[1..],
        ["why", "", "src/a.rs  lines 1-1", "text"]
    );
}

// --- The words -------------------------------------------------------------------------------------

#[test]
fn the_words_take_the_place_of_the_line_and_give_way_to_it() {
    let blocks = vec![question(1, "why\n"), block(2, "below\n")];
    let mut view = view_of(10, blocks, vec![task(1, thinks(), "")]);

    view.take(news(1, says(), 0, "A clock can\nbe s"));
    let rows = [
        "✦ question  at work",
        "why",
        "",
        "answer",
        "A clock can",
        "be s",
        "",
        "src/a.rs  lines 1-1",
        "below",
    ];
    assert_eq!(texts(&view), rows);

    view.take(news(1, calls("nodes", None), 16, ""));
    assert_eq!(texts(&view)[1..4], ["why", "reading", ""]);
}

#[test]
fn a_narrower_window_breaks_the_words_anew() {
    let at_work = task(1, says(), &"word ".repeat(40));
    let mut view = view_of(60, vec![question(1, "why\n")], vec![at_work]);
    view.take(Input::Width { columns: 100 });
    let wide = texts(&view).len();

    view.take(Input::Width { columns: 40 });

    let narrow = texts(&view);
    assert!(narrow.len() > wide, "{narrow:?}");
    assert!(narrow.iter().all(|row| row.chars().count() <= 40));
    assert_eq!(narrow.concat().matches("word").count(), 40);
}

#[test]
fn the_wheel_reaches_the_last_word() {
    let at_work = task(1, says(), &lines("said", 40));
    let mut view = view_of(10, vec![question(1, "why\n")], vec![at_work]);

    view.take(Input::Wheel { rows: 100 });

    let rows = texts(&view);
    assert_eq!(rows[0], "answer");
    assert_eq!(rows[9], "said 40");
}

#[test]
fn a_closed_question_is_its_header_alone() {
    let at_work = vec![task(1, says(), "Words.")];
    let mut view = view_of(10, vec![closed(question(1, "why\n"))], at_work);
    assert_eq!(texts(&view), ["✦ question  at work  ▸"]);

    view.take(list_changed(1, &[1], vec![question(1, "why\n")]));
    assert_eq!(texts(&view)[1..], ["why", "", "answer", "Words."]);
}

// --- No key knows of it ----------------------------------------------------------------------------

/// A question with 3 lines of words below it, and a text of one line.
fn with_words_between() -> View {
    let blocks = vec![question(1, "why\n"), block(2, "below\n")];
    view_of(20, blocks, vec![task(1, says(), "one\ntwo\nthree")])
}

#[test]
fn the_keys_pass_over_the_words() {
    let mut view = with_words_between();
    assert_eq!(at_the_cursor(&view.frame()).1, "why");

    press(&mut view, "j");
    assert_eq!(at_the_cursor(&view.frame()).1, "below");
    press(&mut view, "k");
    assert_eq!(at_the_cursor(&view.frame()).1, "why");
    press(&mut view, "G");
    assert_eq!(at_the_cursor(&view.frame()).1, "below");
    press(&mut view, "g g");
    assert_eq!(at_the_cursor(&view.frame()).1, "why");
}

#[test]
fn all_that_is_selected_has_no_words_in_it() {
    let mut view = with_words_between();

    press(&mut view, "g g V G");

    let selects = |row: &Row| matches!(row, Row::Line { selected, .. } if !selected.is_empty());
    let frame = view.frame();
    let selected = frame.rows.iter().filter(|row| selects(row)).map(text_of);
    assert_eq!(selected.collect::<Vec<_>>(), ["why", "below"]);
}

#[test]
fn a_search_finds_none_of_the_words() {
    let mut view = with_words_between();

    press(&mut view, "/ t w o enter");

    assert_eq!(at_the_cursor(&view.frame()).1, "why");
    let is_found = |row: &Row| matches!(row, Row::Line { found, .. } if !found.is_empty());
    assert!(!view.frame().rows.iter().any(is_found));
}

/// A click on a gap goes to the first line below it, and so does one on the words.
#[test]
fn a_click_on_the_words_goes_where_one_on_a_gap_does() {
    let mut view = with_words_between();
    let row = row_of(&view, "two");

    view.take(Input::Click(Pointer { row, column: 1 }));

    assert_eq!(at_the_cursor(&view.frame()).1, "below");
}

// --- The rows stay where they are ------------------------------------------------------------------

/// The line, 40 rows of words that come in three pieces, and the line again.
fn what_comes(number: u64) -> Vec<Input> {
    let words = lines("said", 40);
    let (one, two) = (words.len() / 3, words.len() / 3 * 2);
    vec![
        news(number, calls("nodes", None), 0, ""),
        news(number, says(), 0, &words[..one]),
        news(number, says(), one, &words[one..two]),
        news(number, says(), two, &words[two..]),
        news(number, calls("find", None), words.len(), ""),
    ]
}

/// A question, and below it or above it a text of 40 lines, and the view over them with the cursor on `mine 20`.
fn on_line_20(question_number: u64) -> View {
    let text = |number| block(number, &lines("mine", 40));
    let blocks = match question_number {
        1 => vec![question(1, "why\n"), text(2)],
        _ => vec![text(1), question(2, "why\n")],
    };
    let at_work = vec![task(question_number, thinks(), "")];
    let mut view = view_of(10, blocks, at_work);
    press(&mut view, "/ m i n e space 2 0 enter");
    view
}

#[test]
fn the_row_of_the_cursor_stays_through_all_that_comes() {
    for question_number in [1, 2] {
        let mut view = on_line_20(question_number);
        let before = view.frame();
        assert_eq!(at_the_cursor(&before).1, "mine 20");

        for news in what_comes(question_number) {
            view.take(news);

            let after = view.frame();
            assert_eq!(at_the_cursor(&after), at_the_cursor(&before));
            assert_eq!(after.scrolled, before.scrolled);
        }
    }
}

#[test]
fn it_stays_with_an_agent_above_it_and_one_below() {
    let blocks = vec![
        question(1, "why\n"),
        block(2, &lines("mine", 40)),
        question(3, "how\n"),
    ];
    let at_work = vec![task(1, thinks(), ""), task(3, thinks(), "")];
    let mut view = view_of(10, blocks, at_work);
    press(&mut view, "/ m i n e space 2 0 enter");
    let before = view.frame();

    for (one, other) in what_comes(1).into_iter().zip(what_comes(3)) {
        view.take(one);
        view.take(other);
        assert_eq!(at_the_cursor(&view.frame()), at_the_cursor(&before));
        assert_eq!(view.frame().scrolled, before.scrolled);
    }
}

#[test]
fn with_the_cursor_out_of_sight_the_first_row_seen_stays() {
    let mut view = on_line_20(1);
    view.take(Input::Wheel { rows: 15 });
    let before = view.frame();
    assert_eq!(before.cursor, None);

    for news in what_comes(1) {
        view.take(news);
        assert_eq!(texts(&view)[1..], rows_of(&before)[1..]);
        assert_eq!(view.frame().scrolled, before.scrolled);
    }
}

fn rows_of(frame: &Frame) -> Vec<String> {
    frame.rows.iter().map(text_of).collect()
}

/// An agent above writes on, while the person reads line 12 of the words of another.
#[test]
fn a_row_of_the_words_that_is_read_stays() {
    let blocks = vec![
        question(1, "why\n"),
        question(2, "how\n"),
        block(3, &lines("mine", 40)),
    ];
    let words = lines("read", 30);
    let at_work = vec![task(1, thinks(), ""), task(2, says(), &words)];
    let mut view = view_of(10, blocks, at_work);
    while row_of_the_first(&view) != Some("read 12".to_string()) {
        view.take(Input::Wheel { rows: 1 });
    }
    let before = view.frame();
    assert_eq!((text_of(&before.rows[0])).as_str(), "answer");

    let writes_on = news(2, says(), words.len(), "read 31\n");
    for news in what_comes(1).into_iter().chain([writes_on]) {
        view.take(news);
        assert_eq!(texts(&view), rows_of(&before));
        assert_eq!(view.frame().scrolled, before.scrolled);
    }
}

fn row_of_the_first(view: &View) -> Option<String> {
    texts(view).get(1).cloned()
}

/// The person reads in the middle of the words, and sees nothing else. The agent goes on with a call, and the words go: the
/// question and the line are there, and not some text from further down.
#[test]
fn where_all_that_is_seen_goes_the_question_is_there() {
    let blocks = vec![question(1, "why\n"), block(2, &lines("mine", 80))];
    let words = lines("read", 60);
    let mut view = view_of(10, blocks, vec![task(1, says(), &words)]);
    view.take(Input::Wheel { rows: 20 });
    assert!(texts(&view)[1].starts_with("read"));
    let scrolled = view.frame().scrolled;

    view.take(news(1, calls("nodes", None), words.len(), ""));

    assert_eq!(texts(&view)[..3], ["✦ question  at work", "why", "reading"]);
    assert_eq!(view.frame().scrolled, scrolled);
}
