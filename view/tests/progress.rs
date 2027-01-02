//! What stands below a question or a task while an agent works on it: one line that says what the agent does now, or the
//! words that it writes, as its answer will stand there. The messages are made by hand.

mod support;

use std::collections::BTreeSet;

use sorcerer_ide::kernel::words::text_of_words;
use sorcerer_ide::protocol::messages::{
    Message, Push, WireBlock, WireDoing, WireProgress, WireRole, WireTask,
};
use sorcerer_ide_view::doing::doing_text;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, role};
use support::{Chance, block, document_at, press, rows_drawn, view_of_blocks_with_mapping};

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

/// They are no text, and can be far from any. So who reads them stays where they read.
#[test]
fn a_click_on_the_words_moves_nothing() {
    for (blocks, said) in [
        (vec![], 60),
        (vec![block(2, &lines("below", 40))], 60),
        (vec![], 3),
    ] {
        let mut view = with_a_long_answer(blocks, said);
        view.take(Input::Wheel { rows: 20 });
        let (seen, selections) = (texts(&view), view.selections().to_vec());
        let row = row_of(&view, &format!("said {}", said.min(25)));

        view.take(Input::Click(Pointer { row, column: 1 }));
        view.take(Input::Drag(Pointer {
            row: row - 1,
            column: 1,
        }));

        assert_eq!(texts(&view), seen);
        assert_eq!(view.selections(), selections);
    }
}

/// The press was on no text, so what is dragged over from there is none either, also where text is under the pointer.
#[test]
fn a_drag_from_the_words_selects_nothing() {
    let mut view = with_words_between();
    let selections = view.selections().to_vec();
    let (words, below) = (row_of(&view, "two"), row_of(&view, "below"));

    view.take(Input::Click(Pointer {
        row: words,
        column: 1,
    }));
    view.take(Input::Drag(Pointer {
        row: below,
        column: 3,
    }));
    assert_eq!(view.selections(), selections);

    view.take(Input::Click(Pointer {
        row: below,
        column: 1,
    }));
    view.take(Input::Drag(Pointer {
        row: below,
        column: 3,
    }));
    assert_ne!(view.selections()[0].anchor(), view.selections()[0].head());
}

// --- It is read by keys ----------------------------------------------------------------------------

/// A window of 10 rows over a question with `said` lines of words below it, and then `blocks`.
fn with_a_long_answer(blocks: Vec<WireBlock>, said: usize) -> View {
    let asked = vec![question(1, "why\n")];
    let all = asked.into_iter().chain(blocks).collect();
    view_of(10, all, vec![task(1, says(), &lines("said", said))])
}

/// Presses `key` until it changes nothing more, and gives the number of each line of the words that was seen, in the order in
/// which they came into sight.
fn lines_read_with(key: &str, view: &mut View) -> Vec<usize> {
    let mut read = Vec::new();
    loop {
        let seen = texts(view);
        for line in seen.iter().filter_map(|row| row.strip_prefix("said ")) {
            let line = line.parse().unwrap();
            if !read.contains(&line) {
                read.push(line);
            }
        }
        press(view, key);
        if texts(view) == seen {
            return read;
        }
    }
}

#[test]
fn half_windows_go_through_the_words() {
    let all: Vec<usize> = (1..=60).collect();
    for blocks in [vec![], vec![block(2, &lines("below", 40))]] {
        let is_last = blocks.is_empty();
        let mut view = with_a_long_answer(blocks, 60);

        assert_eq!(lines_read_with("ctrl-d", &mut view), all);
        let last = if is_last { "said 60" } else { "below 40" };
        assert_eq!(texts(&view)[9], last);

        let back = lines_read_with("ctrl-u", &mut view);
        assert_eq!(back.len(), 60, "{back:?}");
        assert_eq!(at_the_cursor(&view.frame()).1, "why");
    }
}

/// The cursor comes along where there is text in sight again.
#[test]
fn the_cursor_is_in_the_text_below_once_that_is_seen() {
    let mut view = with_a_long_answer(vec![block(2, &lines("below", 40))], 60);
    while !texts(&view).contains(&"below 1".to_string()) {
        press(&mut view, "ctrl-d");
    }

    assert!(at_the_cursor(&view.frame()).1.starts_with("below"));
}

/// The answer comes while it is read by keys. The next key goes on from there, and not from the cursor at the question.
#[test]
fn a_half_window_goes_on_from_what_is_read_once_the_block_is_there() {
    let mut view = with_a_long_answer(vec![], 60);
    press(&mut view, "ctrl-d ctrl-d ctrl-d");
    let first_line = |view: &View| texts(view)[1].clone();
    assert_eq!(first_line(&view), "said 13");

    let words = lines("said", 60);
    let blocks = vec![now("done", &question(1, "why\n")), answer(3, 1, &words)];
    view.take(list_changed(1, &[1, 3], blocks));
    view.take(told(vec![over("done", &task(1, says(), &words))]));
    assert_eq!(first_line(&view), "said 13");
    press(&mut view, "ctrl-d");

    assert_eq!(first_line(&view), "said 18");
    assert!(view.frame().cursor.is_some());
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

// --- The end ---------------------------------------------------------------------------------------

/// `block` with its question or task now `state`.
fn now(state: &str, block: &WireBlock) -> WireBlock {
    let role = WireRole {
        state: Some(state.to_string()),
        ..*block.role.clone().unwrap()
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block.clone()
    }
}

/// Block `number`, the answer to block `of`, of what its agent said last.
fn answer(number: u64, of: u64, words: &str) -> WireBlock {
    let role = WireRole {
        of: Some(of),
        ..role("answer")
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block(number, &text_of_words(words))
    }
}

/// `task` once its agent is gone, as the core tells of it then.
fn over(state: &str, task: &WireTask) -> WireTask {
    WireTask {
        state: state.to_string(),
        doing: None,
        ..task.clone()
    }
}

const SAID: &str = "It is so.\n\n- one\n- two\n\n```\nlet a = 1;";

/// The question is done, its answer is there, and the task is over, in each order that the core could tell of it.
#[test]
fn the_block_of_the_answer_takes_the_place_of_the_words() {
    let asked = question(1, "why\n");
    let task = task(1, says(), SAID);
    let is_done = || list_changed(1, &[1, 9], vec![now("done", &asked)]);
    let is_there = || list_changed(2, &[1, 2, 9], vec![answer(2, 1, SAID)]);
    let is_over = || told(vec![over("done", &task)]);
    let orders = [
        [is_done(), is_there(), is_over()],
        [is_done(), is_over(), is_there()],
        [is_over(), is_done(), is_there()],
    ];
    for order in orders {
        let blocks = vec![asked.clone(), block(9, &lines("mine", 5))];
        let mut view = view_of(30, blocks, vec![task.clone()]);
        assert!(texts(&view).contains(&"let a = 1;".to_string()));
        let before = rows_drawn(&view.frame());

        for push in order {
            view.take(push);
            assert_eq!(rows_drawn(&view.frame())[1..], before[1..]);
        }
        assert_eq!(view.blocks().len(), 3);
    }
}

/// The person reads in the middle of the words and sees nothing else, and then reads the same in the block.
#[test]
fn the_row_that_is_read_is_the_same_in_the_block() {
    let asked = question(1, "why\n");
    let words = lines("read", 60);
    let task = task(1, says(), &words);
    let blocks = vec![asked.clone(), block(9, &lines("mine", 80))];
    let mut view = view_of(10, blocks, vec![task.clone()]);
    view.take(Input::Wheel { rows: 20 });
    let before = view.frame();
    assert!(text_of(&before.rows[1]).starts_with("read"));

    let pushes = [
        list_changed(1, &[1, 9], vec![now("done", &asked)]),
        list_changed(2, &[1, 2, 9], vec![answer(2, 1, &words)]),
        told(vec![over("done", &task)]),
    ];
    for push in pushes {
        view.take(push);
        assert_eq!(rows_drawn(&view.frame()), rows_drawn(&before));
        assert_eq!(view.frame().scrolled, before.scrolled);
    }
}

#[test]
fn code_behind_the_answer_moves_nothing_above_it() {
    let asked = question(1, "why\n");
    let blocks = vec![asked.clone(), block(9, &lines("mine", 5))];
    let mut view = view_of(30, blocks, vec![task(1, says(), SAID)]);
    let before = rows_drawn(&view.frame());
    let end_of_the_words = row_of(&view, "let a = 1;");

    let code = closed(WireBlock {
        role: Some(Box::new(WireRole {
            of: Some(1),
            ..role("code")
        })),
        ..block(3, "fn a() {}\n")
    });
    let blocks = vec![now("done", &asked), answer(2, 1, SAID), code];
    view.take(list_changed(1, &[1, 2, 3, 9], blocks));

    let rows = 1..=end_of_the_words;
    assert_eq!(rows_drawn(&view.frame())[rows.clone()], before[rows]);
}

/// Whatever was there goes at once, and the cursor in the text below stays on its row.
#[test]
fn where_the_agent_has_no_answer_nothing_is_left_below() {
    for (role, state) in [("failed", "failed"), ("open", "stopped"), ("done", "done")] {
        for (doing, words) in [(says(), SAID), (calls("nodes", None), "")] {
            if (state, words) == ("done", SAID) {
                continue;
            }
            let asked = question(1, "why\n");
            let given = task(1, doing, words);
            let is_so = list_changed(1, &[1, 9], vec![now(role, &asked)]);
            let is_over = told(vec![over(state, &given)]);
            for pushes in [[is_so.clone(), is_over.clone()], [is_over, is_so]] {
                let blocks = vec![asked.clone(), block(9, &lines("mine", 80))];
                let mut view = view_of(30, blocks, vec![given.clone()]);
                press(&mut view, "/ m i n e space 4 0 enter");
                let before = view.frame();

                for push in pushes {
                    view.take(push);
                    assert_eq!(at_the_cursor(&view.frame()), at_the_cursor(&before));
                    assert!(!texts(&view).contains(&"thinking".to_string()));
                }
                press(&mut view, "g g");
                assert_eq!(texts(&view)[1..3], ["why", ""]);
                assert!(texts(&view)[4].starts_with("mine 1"));
            }
        }
    }
}

/// A question that failed is given again. The core tells that it is at work before it tells of the new task.
#[test]
fn a_question_that_is_given_again_shows_nothing_of_before() {
    let asked = question(1, "why\n");
    let failed = over("failed", &task(1, says(), SAID));
    let mut view = view_of(30, vec![now("failed", &asked)], vec![failed.clone()]);

    view.take(list_changed(1, &[1], vec![asked]));
    assert!(!texts(&view).contains(&"It is so.".to_string()));

    let anew = WireTask {
        number: 2,
        ..task(1, thinks(), "")
    };
    view.take(told(vec![failed, anew]));
    assert_eq!(texts(&view)[1..], ["why", "thinking"]);
}

// --- Made-up runs ----------------------------------------------------------------------------------

/// Questions between two long texts, and what the core told of them. Each line that an agent writes is there once in a run.
struct Run {
    chance: Chance,
    view: View,
    blocks: Vec<WireBlock>,
    tasks: Vec<WireTask>,
    list: u64,
    next_number: u64,
    lines_written: usize,
}

impl Run {
    fn of(seed: u64) -> Run {
        let blocks = vec![
            block(1, &lines("above", 30)),
            question(2, "why\n"),
            block(3, &lines("below", 30)),
        ];
        let tasks = vec![task(2, thinks(), "")];
        let mut view = view_of(12, blocks.clone(), tasks.clone());
        press(&mut view, "/ b e l o w space 3 enter");
        Run {
            chance: Chance(seed),
            view,
            blocks,
            tasks,
            list: 0,
            next_number: 4,
            lines_written: 0,
        }
    }

    fn take_a_step(&mut self) {
        match self.chance.below(10) {
            0..=3 => self.an_agent_writes(),
            4 => self.an_agent_calls(),
            5 | 6 => self.a_key_moves(),
            7 => {
                let rows = [-7, -2, 3, 9][self.chance.below(4)];
                self.view.take(Input::Wheel { rows });
            }
            8 => self.an_agent_ends(),
            _ => self.another_question(),
        }
    }

    fn a_key_moves(&mut self) {
        let keys = ["j", "k", "ctrl-d", "ctrl-u", "g g", "G"];
        let key = keys[self.chance.below(keys.len())];
        press(&mut self.view, key);
    }

    /// The place in the list of a task at work, if there is one.
    fn one_at_work(&mut self) -> Option<usize> {
        let all = 0..self.tasks.len();
        let at_work: Vec<usize> = all
            .filter(|index| self.tasks[*index].doing.is_some())
            .collect();
        (!at_work.is_empty()).then(|| at_work[self.chance.below(at_work.len())])
    }

    fn an_agent_writes(&mut self) {
        let Some(index) = self.one_at_work() else {
            return;
        };
        let count = 1 + self.chance.below(5);
        let first = self.lines_written;
        self.lines_written += count;
        let written: String = (first..first + count)
            .map(|line| format!("said {line}\n"))
            .collect();
        let goes_on = self.tasks[index].doing == Some(says());
        let from = if goes_on {
            self.tasks[index].words.len()
        } else {
            0
        };
        self.hears(index, says(), from, &written);
    }

    fn an_agent_calls(&mut self) {
        if let Some(index) = self.one_at_work() {
            let from = self.tasks[index].words.len();
            self.hears(index, calls("nodes", None), from, "");
        }
    }

    fn hears(&mut self, index: usize, doing: WireDoing, from: usize, text: &str) {
        let task = &mut self.tasks[index];
        task.words = format!("{}{text}", &task.words[..from]);
        task.doing = Some(doing.clone());
        let push = news(task.number, doing, from, text);
        self.arrives(push);
    }

    fn an_agent_ends(&mut self) {
        let Some(index) = self.one_at_work() else {
            return;
        };
        let task = self.tasks[index].clone();
        let asked = self.place_of(task.in_block.unwrap());
        let has_an_answer = !task.words.is_empty() && !self.chance.is_one_in(4);
        let state = if has_an_answer { "done" } else { "failed" };

        self.blocks[asked] = now(state, &self.blocks[asked]);
        self.lists_anew(vec![self.blocks[asked].clone()]);
        if has_an_answer {
            let answer = answer(self.next_number, task.in_block.unwrap(), &task.words);
            self.next_number += 1;
            self.blocks.insert(asked + 1, answer.clone());
            self.lists_anew(vec![answer]);
        }
        self.tasks[index] = over(state, &task);
        self.arrives(told(self.tasks.clone()));
    }

    /// It is made behind a block that is neither the last nor has an answer behind it.
    fn another_question(&mut self) {
        let may_be_behind = |index: &usize| {
            let next = &self.blocks[index + 1];
            next.role.as_ref().is_none_or(|role| role.kind != "answer")
        };
        let places: Vec<usize> = (0..self.blocks.len() - 1).filter(may_be_behind).collect();
        let place = places[self.chance.below(places.len())];
        let number = self.next_number;
        self.next_number += 1;
        let asked = question(number, "how\n");
        self.blocks.insert(place + 1, asked.clone());
        self.lists_anew(vec![asked]);
        self.tasks.push(task(number, thinks(), ""));
        self.arrives(told(self.tasks.clone()));
    }

    fn place_of(&self, number: u64) -> usize {
        let is_it = |block: &WireBlock| block.number == number;
        self.blocks.iter().position(is_it).unwrap()
    }

    fn lists_anew(&mut self, given: Vec<WireBlock>) {
        self.list += 1;
        let order: Vec<u64> = self.blocks.iter().map(|block| block.number).collect();
        self.arrives(list_changed(self.list, &order, given));
    }

    /// Something comes from the core. The cursor, if it was seen, is on its row, and no line is there twice.
    fn arrives(&mut self, push: Input) {
        let before = self.view.frame();
        self.view.take(push);
        let after = self.view.frame();
        if before.cursor.is_some() {
            assert_eq!(at_the_cursor(&after), at_the_cursor(&before));
        }
        assert_eq!(after.scrolled, before.scrolled);
        self.is_there_once(&after);
    }

    fn is_there_once(&self, frame: &Frame) {
        let texts = rows_of(frame);
        let said: Vec<&String> = texts
            .iter()
            .filter(|text| text.starts_with("said"))
            .collect();
        let different: BTreeSet<&&String> = said.iter().collect();
        assert_eq!(different.len(), said.len(), "{texts:?}");
    }

    /// Every block, and below each question at work what its agent does.
    fn all_of_it_is_there(&mut self) {
        self.view.take(Input::Resize { rows: 5_000 });
        let frame = self.view.frame();
        self.is_there_once(&frame);
        let texts = rows_of(&frame);
        for block in &self.blocks {
            for line in block.text.lines() {
                assert!(texts.iter().any(|text| text == line), "no {line}");
            }
        }
        let headers = frame.rows.iter();
        let headers = headers.filter(|row| matches!(row, Row::Header { .. }));
        let writing = |task: &&WireTask| task.doing == Some(says());
        let writing = self.tasks.iter().filter(writing).count();
        assert_eq!(headers.count(), self.blocks.len() + writing);
    }
}

#[test]
fn in_made_up_runs_the_cursor_stays_and_every_block_is_there_once() {
    for seed in 0..300 {
        let mut run = Run::of(seed);
        for _ in 0..30 {
            run.take_a_step();
        }
        run.all_of_it_is_there();
    }
}
