//! The rows of the view: what a window of a given size shows of the copy, and how the wheel moves
//! it. Version A of `fixed_clock.rs` gives 39 rows: one header and 38 lines.

mod support;

use std::time::Duration;

use sorcerer_ide::protocol::messages::{Answer, Message, Reply, WireBlock, WireDocument};
use sorcerer_ide_view::color::colors::{Color, NoColors};
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::layout::{Arrival, DocumentLayout};
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::text::Place;
use sorcerer_ide_view::to_review::Margin;
use sorcerer_ide_view::view::View;
use support::{A_PATH, SYSTEM_CLOCK_PATH, TestCore, run};

const WAIT: Duration = Duration::from_secs(10);

fn view_of_version_a() -> View {
    let core = TestCore::with_version_a();
    let mut view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(NoColors),
        default_mapping(),
    );
    settle(&mut view, &core.watching_main(), WAIT).unwrap();
    view
}

fn block(file: &str, text: &str) -> WireBlock {
    let lines = text.lines().count();
    WireBlock {
        number: 1,
        file: file.to_string(),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, lines),
        text: text.to_string(),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    }
}

fn view_of(blocks: Vec<WireBlock>, rows: usize) -> View {
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    let document = WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks,
    };
    let reply = Reply::Ok(Answer::Document(document));
    view.take(Input::FromCore(Message::Reply(reply)));
    view.take(Input::Resize { rows });
    view
}

fn line_numbers(frame: &Frame) -> Vec<usize> {
    frame
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Line { line, .. } => Some(*line),
            Row::Gap | Row::Doing { .. } | Row::Header { .. } => None,
        })
        .collect()
}

fn texts(frame: &Frame) -> Vec<String> {
    frame
        .rows
        .iter()
        .map(|row| match row {
            Row::Gap | Row::Doing { .. } => String::new(),
            Row::Header { text, .. } => format!("# {text}"),
            Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        })
        .collect()
}

/// The layout of `blocks`, of which nothing was shown before.
fn layout_of(blocks: &[WireBlock]) -> DocumentLayout {
    let nothing = DocumentLayout::default();
    DocumentLayout::after(nothing, blocks, Arrival::FromElsewhere, &NoColors)
}

#[test]
fn a_window_of_20_rows_shows_the_header_and_19_lines() {
    let mut view = view_of_version_a();

    view.take(Input::Resize { rows: 20 });
    let frame = view.frame();

    assert_eq!(frame.rows.len(), 20);
    assert_eq!(
        frame.rows[0],
        Row::Header {
            text: "src/platform/adapters/fixed_clock.rs  lines 1-38".into(),
            star: None,
            brought: None,
            has_the_cursor: true,
            block: 1,
            at_work: None,
        }
    );
    assert_eq!(line_numbers(&frame), (1..=19).collect::<Vec<_>>());
    assert_eq!(frame.status, "main  1 block");
}

#[test]
fn the_wheel_moves_the_top_and_stops_at_both_ends() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 20 });

    view.take(Input::Wheel { rows: 5 });
    assert_eq!(line_numbers(&view.frame()), (6..=24).collect::<Vec<_>>());
    view.take(Input::Wheel { rows: 100 });
    assert_eq!(line_numbers(&view.frame()), (20..=38).collect::<Vec<_>>());
    view.take(Input::Wheel { rows: -1000 });
    assert!(matches!(view.frame().rows[0], Row::Header { .. }));
}

#[test]
fn line_36_is_one_plain_run_and_the_runs_of_a_line_join_to_its_text() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 39 });

    let frame = view.frame();

    let Row::Line { line, runs, .. } = &frame.rows[36] else {
        panic!("not a line: {:?}", frame.rows[36]);
    };
    assert_eq!(*line, 36);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "        self.time");
    assert_eq!(runs[0].color, Color::Plain);
    let source: Vec<&str> = support::VERSION_A.lines().collect();
    for row in &frame.rows[1..] {
        if let Row::Line { line, runs, .. } = row {
            let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
            assert_eq!(joined, source[line - 1]);
        }
    }
}

#[test]
fn a_window_taller_than_the_document_shows_it_all_and_nothing_moves_it() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 60 });
    let before = view.frame();

    view.take(Input::Wheel { rows: 7 });

    assert_eq!(before.rows.len(), 39);
    assert_eq!(view.frame(), before);
}

#[test]
fn a_window_of_no_rows_gives_no_rows_and_keeps_its_top() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 20 });
    view.take(Input::Wheel { rows: 5 });
    let before = view.frame();

    view.take(Input::Resize { rows: 0 });
    assert!(view.frame().rows.is_empty());
    view.take(Input::Resize { rows: 20 });

    assert_eq!(view.frame(), before);
}

#[test]
fn growing_the_window_at_the_end_keeps_the_last_row_at_the_bottom() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 20 });
    view.take(Input::Wheel { rows: 100 });

    view.take(Input::Resize { rows: 30 });

    let numbers = line_numbers(&view.frame());
    assert_eq!(numbers, (10..=38).collect::<Vec<_>>());
}

#[test]
fn an_empty_document_gives_no_rows() {
    let view = view_of(vec![], 20);

    let frame = view.frame();

    assert!(frame.rows.is_empty());

    assert!(frame.start_page.is_some());
    assert_eq!(frame.status, "main  no blocks");
}

#[test]
fn a_view_that_has_heard_nothing_gives_an_empty_frame() {
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    view.take(Input::Resize { rows: 20 });

    let frame = view.frame();

    assert!(frame.rows.is_empty());

    assert_eq!(frame.start_page, None);
    assert_eq!(frame.status, "");
}

#[test]
fn a_block_of_an_empty_file_gives_its_header_and_one_empty_line() {
    let mut empty = block("src/empty.rs", "");
    empty.lines = (0, 0);
    let view = view_of(vec![empty], 20);

    let frame = view.frame();

    assert_eq!(texts(&frame), ["# src/empty.rs  lines 0-0", ""]);
    let cursor = frame.cursor.unwrap();
    assert_eq!((cursor.row, cursor.column), (1, 0));
}

#[test]
fn a_last_line_with_no_line_end_is_shown_and_one_with_a_line_end_has_no_row_after_it() {
    let without = view_of(vec![block("src/a.rs", "one\ntwo")], 20);
    let with = view_of(vec![block("src/a.rs", "one\ntwo\n")], 20);

    assert_eq!(
        texts(&without.frame()),
        ["# src/a.rs  lines 1-2", "one", "two"]
    );
    assert_eq!(
        texts(&with.frame()),
        ["# src/a.rs  lines 1-2", "one", "two"]
    );
}

#[test]
fn a_blank_line_in_the_middle_is_a_row_with_no_runs() {
    let view = view_of(vec![block("src/a.rs", "one\n\ntwo\n")], 20);

    let frame = view.frame();

    assert_eq!(
        frame.rows[2],
        Row::Line {
            line: 2,
            margin: Margin::Nothing,
            runs: vec![],
            selected: vec![],
            found: vec![],
            found_here: None,
        }
    );
}

#[test]
fn a_tab_goes_to_the_next_stop_of_four_columns() {
    let view = view_of(vec![block("src/a.rs", "a\tb\n\tx\n")], 20);

    let rows = texts(&view.frame());

    assert_eq!(rows[1], "a   b");
    assert_eq!(rows[2], "    x");
}

#[test]
fn a_carriage_return_before_a_line_end_is_not_drawn() {
    let view = view_of(vec![block("src/a.rs", "fn a() {}\r\nfn b() {}\r\n")], 20);

    let rows = texts(&view.frame());

    assert_eq!(rows[1], "fn a() {}");
    assert_eq!(rows[2], "fn b() {}");
    assert!(!rows.iter().any(|row| row.contains('\r')));
}

#[test]
fn two_blocks_give_header_lines_header_lines_with_a_gap_between_them() {
    let view = view_of(
        vec![block(SYSTEM_CLOCK_PATH, "a\nb\n"), block(A_PATH, "c\nd\n")],
        20,
    );

    assert_eq!(
        texts(&view.frame()),
        [
            "# src/platform/adapters/system_clock.rs  lines 1-2",
            "a",
            "b",
            "",
            "# src/platform/adapters/fixed_clock.rs  lines 1-2",
            "c",
            "d",
        ]
    );
    assert_eq!(view.frame().status, "main  2 blocks");
}

#[test]
fn a_window_can_start_in_the_second_block() {
    let mut view = view_of(
        vec![block("src/a.rs", "a\nb\n"), block("src/b.rs", "c\nd\n")],
        3,
    );

    view.take(Input::Wheel { rows: 4 });

    assert_eq!(texts(&view.frame()), ["# src/b.rs  lines 1-2", "c", "d"]);
}

#[test]
fn a_block_that_is_not_shown_gives_its_header_and_no_lines() {
    let mut lost = block("src/b.rs", "two\n");
    lost.state = "lost".to_string();
    let mut unreadable = block("src/c.rs", "three\n");
    unreadable.state = "unreadable".to_string();
    unreadable.reason = Some("it is not UTF-8".to_string());
    let mut unsaved = block("src/d.rs", "four\n");
    unsaved.unsaved = true;

    let view = view_of(vec![lost, unreadable, unsaved], 20);

    assert_eq!(
        texts(&view.frame()),
        [
            "# src/b.rs  lines 1-1  lost",
            "",
            "# src/c.rs  lines 1-1  unreadable: it is not UTF-8",
            "",
            "# src/d.rs  lines 1-1  unsaved",
            "four",
        ]
    );
}

/// Such a block may have no text to tell it by. A whole file is told by its path, and a block that shows its
/// text by that.
#[test]
fn the_header_of_a_lost_block_has_its_label() {
    let now = WireBlock {
        kind: "function_item".to_string(),
        first_line: "fn now(&self) -> SystemTime {".to_string(),
        lines: (35, 37),
        ..block("src/a.rs", "")
    };
    let in_state = |state: &str, reason: Option<&str>, block: &WireBlock| WireBlock {
        state: state.to_string(),
        reason: reason.map(str::to_string),
        ..block.clone()
    };
    let not_utf8 = Some("src/a.rs is not UTF-8 text.");
    let blocks = vec![
        in_state("lost", None, &now),
        in_state("unreadable", not_utf8, &now),
        in_state("lost", None, &block("src/b.rs", "one\n")),
        now,
    ];

    let frame = view_of(blocks, 20).frame();

    assert_eq!(
        texts(&frame)[..7],
        [
            "# src/a.rs  lines 35-37  lost  function_item fn now(&self) -> SystemTime {",
            "",
            "# src/a.rs  lines 35-37  unreadable: src/a.rs is not UTF-8 text.  function_item fn now(&self) -> SystemTime {",
            "",
            "# src/b.rs  lines 1-1  lost",
            "",
            "# src/a.rs  lines 35-37",
        ]
    );
}

#[test]
fn only_the_visible_rows_are_made_of_a_block_of_100000_lines() {
    let text = "let x = 1;\n".repeat(100_000);
    let mut view = view_of(vec![block("src/big.rs", &text)], 20);

    assert_eq!(view.frame().rows.len(), 20);
    view.take(Input::Wheel { rows: 1_000_000 });
    let frame = view.frame();

    assert_eq!(frame.rows.len(), 20);
    assert_eq!(line_numbers(&frame), (99_982..=100_000).collect::<Vec<_>>());
}

#[test]
fn a_new_document_with_fewer_rows_pulls_the_top_back() {
    let mut view = view_of(vec![block("src/a.rs", &"x\n".repeat(50))], 10);
    view.take(Input::Wheel { rows: 1000 });

    let short = WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks: vec![block("src/a.rs", "x\ny\n")],
    };
    let reply = Reply::Ok(Answer::Document(short));
    view.take(Input::FromCore(Message::Reply(reply)));

    assert_eq!(texts(&view.frame()), ["# src/a.rs  lines 1-2", "x", "y"]);
}

#[test]
fn asking_the_layout_for_the_most_rows_from_below_the_top_gives_the_rest() {
    let blocks = vec![block("src/a.rs", "a\nb\n")];
    let layout = layout_of(&blocks);

    let rows = layout.rows(&blocks, 1, usize::MAX, &[], None, None);

    assert_eq!(rows.len(), 2);
}

#[test]
fn a_position_and_its_drawn_place_give_each_other_back() {
    let blocks = vec![block("src/a.rs", "\tab\n        x\né\n")];
    let layout = layout_of(&blocks);
    let text = layout.text(&blocks);

    for (byte, row, column) in [(0, 1, 0), (1, 1, 4), (3, 1, 6), (8, 2, 4), (14, 3, 0)] {
        let position = Position { block: 1, byte };
        let place = Place { row, column };
        assert_eq!(text.place_of(position), Some(place));
        assert_eq!(text.nearest_to_place(place), Some(position));
    }
}

#[test]
fn a_place_with_no_character_gives_the_nearest_one() {
    let blocks = vec![block("src/a.rs", "a\tb\r\n")];
    let layout = layout_of(&blocks);
    let text = layout.text(&blocks);

    for (place, row, column, byte) in [
        ("inside the tab", 1, 2, 1),
        ("past the line's end", 1, 40, 3),
        ("on the header", 0, 0, 0),
        ("below the last row", 2, 0, 0),
    ] {
        let nearest = text.nearest_to_place(Place { row, column });
        assert_eq!(nearest, Some(Position { block: 1, byte }), "{place}");
    }
}

#[test]
fn a_position_no_row_shows_has_no_place() {
    let blocks = vec![block("src/a.rs", "é\n")];
    let layout = layout_of(&blocks);
    let text = layout.text(&blocks);

    for (block, byte) in [(1, 1), (1, 9), (2, 0)] {
        assert_eq!(text.place_of(Position { block, byte }), None);
    }
}

/// Version A ends with the line end of line 38, `}`: byte 1045 is that line end, and 1046 the end
/// of the text.
#[test]
fn the_end_of_the_text_is_drawn_at_the_end_of_its_last_line() {
    let blocks = vec![block(A_PATH, support::VERSION_A)];
    let layout = layout_of(&blocks);
    let text = layout.text(&blocks);

    for byte in [1045, 1046] {
        let place = Place { row: 38, column: 1 };
        assert_eq!(text.place_of(Position { block: 1, byte }), Some(place));
    }
}

#[test]
fn the_header_of_the_block_with_the_cursor_says_so() {
    let mut view = view_of(vec![numbered(1, "a\nb\n"), numbered(2, "c\n")], 20);

    assert_eq!(
        texts(&view.frame()),
        [
            "# src/a.rs  lines 1-2",
            "a",
            "b",
            "",
            "# src/a.rs  lines 1-1",
            "c"
        ]
    );
    assert_eq!(view.frame().rows[3], Row::Gap);
    assert_eq!(cursor_marks(&view.frame()), [true, false]);

    run(&mut view, "move down");
    run(&mut view, "move down");

    assert_eq!(view.frame().cursor.unwrap().row, 5);
    assert_eq!(cursor_marks(&view.frame()), [false, true]);
}

#[test]
fn a_long_block_scrolled_to_its_middle_keeps_its_header_on_the_first_row() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 10 });

    view.take(Input::Wheel { rows: 15 });
    let frame = view.frame();

    assert!(matches!(frame.rows[0], Row::Header { .. }));
    assert_eq!(line_numbers(&frame), (16..=24).collect::<Vec<_>>());
}

#[test]
fn going_up_never_puts_the_cursor_on_the_first_row() {
    let mut view = view_of_version_a();
    view.take(Input::Resize { rows: 10 });
    run(&mut view, "move line");

    for line in (1..38).rev() {
        run(&mut view, "move up");
        let frame = view.frame();
        let cursor = frame.cursor.expect("the cursor is shown").row;
        assert!(cursor >= 1, "line {line}");
        assert!(matches!(frame.rows[cursor], Row::Line { line: at, .. } if at == line));
    }
}

#[test]
fn a_click_on_the_first_row_or_on_a_gap_goes_to_the_first_line_below_it() {
    let text = "a\nb\nc\nd\n";
    let mut view = view_of(vec![numbered(1, text), numbered(2, "e\n")], 5);

    view.take(Input::Wheel { rows: 2 });
    for (row, block, byte) in [(0, 1, 4), (1, 1, 4), (2, 1, 6), (3, 2, 0)] {
        view.take(Input::Click(Pointer { row, column: 0 }));
        let head = view.selections()[0].head();
        assert_eq!(head, Position { block, byte }, "row {row}");
    }
}

#[test]
fn with_the_top_on_a_gap_the_first_row_is_the_header_of_the_block_above_it() {
    let mut view = view_of(vec![numbered(1, "a\nb\n"), numbered(2, "c\nd\n")], 3);

    view.take(Input::Wheel { rows: 3 });

    assert_eq!(
        texts(&view.frame()),
        ["# src/a.rs  lines 1-2", "# src/a.rs  lines 1-2", "c"]
    );
}

#[test]
fn a_half_window_ends_where_the_cursor_is_shown() {
    let blocks = (1..=6).map(|number| numbered(number, "a\nb\n")).collect();
    let mut view = view_of(blocks, 6);

    for target in ["half_window_down", "half_window_up"] {
        for press in 1..=8 {
            run(&mut view, &format!("move {target}"));
            assert!(view.frame().cursor.is_some(), "{target} {press}");
        }
    }
}

#[test]
fn a_window_of_two_rows_shows_the_line_of_the_cursor_under_its_header() {
    for rows in 0..=2 {
        let mut view = view_of(vec![numbered(1, "a\nb\n"), numbered(2, "c\nd\n")], rows);
        for action in [
            "move down",
            "move down",
            "move up",
            "move line",
            "move first_line",
        ] {
            run(&mut view, action);
            let frame = view.frame();
            assert_eq!(frame.rows.len(), rows, "{action}");
            let cursor = frame.cursor.map(|cursor| cursor.row);
            assert_eq!(cursor, (rows == 2).then_some(1), "{rows} rows, {action}");
        }
        view.take(Input::Click(Pointer { row: 0, column: 0 }));
        view.take(Input::Wheel { rows: 100 });
        view.take(Input::Wheel { rows: -100 });
        view.take(Input::Resize { rows: 20 });
        assert_eq!(view.frame().rows.len(), 7);
    }
}

/// Block number `number` of `src/a.rs`, for a document of more than one block.
fn numbered(number: u64, text: &str) -> WireBlock {
    WireBlock {
        number,
        ..block("src/a.rs", text)
    }
}

/// Of each header shown, top first, whether it says its block has the cursor.
fn cursor_marks(frame: &Frame) -> Vec<bool> {
    frame
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Header { has_the_cursor, .. } => Some(*has_the_cursor),
            Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
        })
        .collect()
}
