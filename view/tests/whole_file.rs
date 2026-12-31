//! `space z`: the whole file in the place of a block, and the blocks of before in the place of the whole file. The cursor
//! stays on its line of the file and on its row of the window.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock, WirePlace};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::view::View;
use support::asked::edits_in;
use support::by_hand::{answered, list_changed, refused, text_of_main};
use support::{A_PATH, Desk, block, document_at, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The row of the window that the cursor is on, the line of the file there, and the column.
fn row_line_and_column(view: &View) -> (usize, usize, usize) {
    let frame = view.frame();
    let cursor = frame.cursor.expect("the cursor is in the window");
    match &frame.rows[cursor.row] {
        Row::Line { line, .. } => (cursor.row, *line, cursor.column),
        other => panic!("not a line: {other:?}"),
    }
}

fn numbers(view: &View) -> Vec<u64> {
    view.blocks().iter().map(|block| block.number).collect()
}

fn kinds(view: &View) -> Vec<&str> {
    let blocks = view.blocks().iter();
    blocks.map(|block| block.kind.as_str()).collect()
}

/// 60 functions of 3 lines each with an empty line below: `f1` is on the lines 1 to 3, and `f30` on 117 to 119.
fn sixty_functions() -> String {
    (1..=60)
        .map(|number| format!("fn f{number}() {{\n    let one = {number};\n}}\n\n"))
        .collect()
}

/// A desk on `functions` of that file, each a block.
fn desk_on(functions: &[usize]) -> Desk {
    let first_lines: Vec<String> = functions
        .iter()
        .map(|number| format!("fn f{number}() {{"))
        .collect();
    let first_lines: Vec<&str> = first_lines.iter().map(String::as_str).collect();
    Desk::on_nodes_of(&sixty_functions(), &first_lines)
}

// --- With a core -----------------------------------------------------------------------------------

#[test]
fn space_z_shows_the_whole_file_and_the_cursor_stays_on_its_row() {
    let mut desk = desk_on(&[29, 30]);
    desk.press("G k w");
    let before = row_line_and_column(&desk.view);
    assert_eq!((before.1, before.2), (118, 4));

    desk.press("space z");

    assert_eq!(kinds(&desk.view), ["file"]);
    assert_eq!(row_line_and_column(&desk.view), before);
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn again_it_shows_the_block_of_before_and_the_cursor_stays_on_its_row() {
    let mut desk = desk_on(&[30]);
    desk.press("j w");
    let before = (numbers(&desk.view), row_line_and_column(&desk.view));

    desk.press("space z");
    assert_eq!(kinds(&desk.view), ["file"]);
    desk.press("space z");

    let after = (numbers(&desk.view), row_line_and_column(&desk.view));
    assert_eq!(after, before);
}

/// The cursor goes to the line that it is on by then, and not to where it was in the block.
#[test]
fn two_blocks_of_one_file_both_come_back() {
    let mut desk = desk_on(&[29, 30]);
    let blocks = numbers(&desk.view);
    desk.press("space z 1 1 8 G");

    desk.press("space z");

    assert_eq!(numbers(&desk.view), blocks);
    assert_eq!(desk.view.selections()[0].head().block, blocks[1]);
    assert_eq!(row_line_and_column(&desk.view).1, 118);
}

#[test]
fn from_a_line_that_no_block_has_the_cursor_goes_to_the_first_block() {
    let mut desk = desk_on(&[29, 30]);
    desk.press("j space z 5 G");
    assert_eq!(row_line_and_column(&desk.view).1, 5);

    desk.press("space z");

    assert_eq!(row_line_and_column(&desk.view), (1, 113, 0));
}

/// The four blanks that all lines of `now` share are hidden in its block, and shown in the whole file.
#[test]
fn a_block_deep_in_its_file_keeps_the_column_that_its_hidden_blanks_give() {
    let mut desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    desk.press("j");
    let byte_in_the_line = "        ".len();
    assert_eq!(row_line_and_column(&desk.view).1, 36);

    desk.press("space z");

    let (_, line, column) = row_line_and_column(&desk.view);
    assert_eq!((line, column), (36, byte_in_the_line - 4));
}

/// Every line is in the column that it was in: the blanks are hidden again.
#[test]
fn an_indented_block_is_drawn_after_there_and_back_as_before() {
    let mut desk = Desk::on_nodes(&[
        "pub fn at(time: SystemTime) -> Self {",
        "fn now(&self) -> SystemTime {",
    ]);
    desk.press("j");
    let before = desk.view.frame().rows;

    desk.press("space z");
    assert_ne!(desk.view.frame().rows, before);
    desk.press("space z");
    assert_eq!(desk.view.frame().rows, before);

    desk.take_all_that_is_told();
    assert_eq!(desk.view.frame().rows, before);
}

/// Both are indented in the file, and neither in its block.
#[test]
fn a_method_typed_below_the_block_hides_its_blanks_too_once_it_is_divided_off() {
    let mut desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    desk.press("j j space z o f n space n e w ( ) space { } escape space z");
    desk.take_all_that_is_told();

    let first_rows = desk.view.frame().rows.into_iter().filter_map(first_letters);
    let first_rows: Vec<String> = first_rows.filter(|text| text.starts_with("fn")).collect();
    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(first_rows, ["fn now(&self) -> SystemTime {", "fn new() {}"]);
}

/// The text of a row as it is drawn, or `None` where it is not one of the text.
fn first_letters(row: Row) -> Option<String> {
    match row {
        Row::Line { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
        _ => None,
    }
}

#[test]
fn on_a_file_opened_whole_it_says_that_nothing_is_smaller() {
    let mut desk = Desk::on_version_a();
    desk.press("j j");
    let before = row_line_and_column(&desk.view);

    desk.press("space z");

    let says = "there is no smaller block of this file to go back to";
    assert_eq!(desk.view.status(), says);
    assert_eq!(kinds(&desk.view), ["file"]);
    assert_eq!(row_line_and_column(&desk.view), before);
}

#[test]
fn scrolled_is_the_same_so_nothing_slides() {
    let mut desk = desk_on(&[10, 11, 12, 13, 14, 15, 16, 17]);
    desk.press("ctrl-d j");
    let scrolled = desk.view.frame().scrolled;
    assert_eq!(scrolled, 10);

    desk.press("space z");
    assert_eq!(desk.view.frame().scrolled, scrolled);
    desk.press("space z");
    assert_eq!(desk.view.frame().scrolled, scrolled);
}

/// The person typed a function below the one of the block, in the whole file. Going back shows it as a block of its own,
/// and the cursor is in it, as its line is.
#[test]
fn a_function_typed_in_the_whole_file_is_a_block_of_its_own_afterwards() {
    let mut desk = desk_on(&[30]);
    desk.press("j j space z o f n space n e w ( ) space { } escape");
    let line = row_line_and_column(&desk.view).1;
    assert_eq!(line, 120);

    desk.press("space z");
    desk.take_all_that_is_told();

    let first_lines: Vec<&str> = desk
        .view
        .blocks()
        .iter()
        .map(|block| block.first_line.as_str())
        .collect();
    assert_eq!(first_lines, ["fn f30() {", "fn new() {}"]);
    assert_eq!(row_line_and_column(&desk.view).1, line);
}

/// What was typed outside of the block is seen no more, and is saved all the same.
#[test]
fn what_was_typed_elsewhere_in_the_whole_file_is_saved_afterwards() {
    let mut desk = desk_on(&[30]);
    desk.press("space z g g i / / space x enter escape space z");

    desk.press("space w");

    assert_eq!(desk.view.status(), format!("{A_PATH} saved"));
    let written = desk.core.disk.read(A_PATH).unwrap();
    assert!(written.starts_with("// x\nfn f1() {"), "{written}");
}

/// `f30` is 3 lines further down by the time that the core is asked, or answers. What is typed behind the key is for the
/// line that the cursor was on, there and back.
#[test]
fn an_agent_that_adds_lines_above_leaves_the_cursor_on_its_line() {
    for from_the_whole_file in [false, true] {
        for is_asked_before in [false, true] {
            let mut desk = desk_on(&[29, 30]);
            desk.press("G k w");
            if from_the_whole_file {
                desk.press("space z");
            }

            press(&mut desk.view, "space z i Q");
            let asked = is_asked_before.then(|| desk.view.next_request().unwrap());
            desk.core
                .agent_puts_above(A_PATH, "fn f2() {", "fn added() {\n}\n");
            desk.take_pushes_until(|view| row_line_and_column(view).1 == 121);
            if let Some(request) = asked {
                desk.link.ask(&request).unwrap();
            }
            desk.let_the_reply_come();

            let typed: String = desk
                .view
                .blocks()
                .iter()
                .map(|block| block.text.as_str())
                .collect();
            let case = format!("{from_the_whole_file} {is_asked_before}");
            assert!(typed.contains("    Qlet one = 30;"), "{case}: {typed}");
            assert_eq!(row_line_and_column(&desk.view).1, 121, "{case}");
        }
    }
}

// --- By hand ---------------------------------------------------------------------------------------

/// Block `number` of `src/a.rs`, whose first line is line `first` of it.
fn part(number: u64, first: usize, text: &str) -> WireBlock {
    let whole = block(number, text);
    WireBlock {
        kind: "function_item".to_string(),
        lines: (first, first + whole.lines.1 - 1),
        ..whole
    }
}

/// Lines 1 to 4 of the file as block 9, the whole of it.
fn the_file() -> WireBlock {
    WireBlock {
        kind: "file".to_string(),
        ..block(9, "one\ntwo\nthree\nfour\n")
    }
}

/// Line 3 of the file.
fn the_third() -> WireBlock {
    part(1, 3, "three\n")
}

fn to_the_whole_file() -> Request {
    Request::AddBlock {
        document: "main".to_string(),
        file: the_third().file,
        node: None,
        at: None,
        place: WirePlace::Below(1),
    }
}

fn the_whole_file_is_shown() -> Input {
    answered(Answer::BlockAdded {
        block: the_file(),
        at: 0,
        was_there: false,
    })
}

/// The list of the blocks may be told of before the reply, before the reading, or after it.
#[test]
fn keys_typed_behind_it_wait_and_go_into_the_new_block() {
    for the_list_comes in [
        "before the reply",
        "before the reading",
        "after the reading",
    ] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![the_third()]);
        press(&mut view, "l l space z");
        assert_eq!(view.next_request(), Some(to_the_whole_file()));
        press(&mut view, "i x");
        assert_eq!(view.next_request(), None);

        let the_list = || list_changed(1, &[9], vec![the_file()]);
        if the_list_comes == "before the reply" {
            view.take(the_list());
        }
        view.take(the_whole_file_is_shown());
        assert_eq!(view.next_request(), Some(text_of_main()));
        if the_list_comes == "before the reading" {
            view.take(the_list());
        }
        view.take(document_at(1, vec![the_file()]));
        if the_list_comes == "after the reading" {
            view.take(the_list());
        }

        let asked = view.next_request().expect("the x is typed");
        let edits = edits_in(asked).expect("something else than an edit is asked");
        let edits: Vec<_> = edits
            .into_iter()
            .map(|edit| (edit.block, edit.range, edit.text))
            .collect();
        let two_into_line_3 = "one\ntwo\nth".len();
        let x = (9, (two_into_line_3, two_into_line_3), "x".to_string());
        assert_eq!(edits, [x], "{the_list_comes}");
    }
}

/// The cursor is still in the text that the keys were typed for.
#[test]
fn keys_typed_behind_a_refusal_go_into_the_block_that_stays() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![the_third()]);
    press(&mut view, "space z");
    assert_eq!(view.next_request(), Some(to_the_whole_file()));
    press(&mut view, "i x");

    view.take(refused("no_such_file"));

    assert_eq!(view.status(), "no.");
    let asked = view.next_request().expect("the x is typed");
    let edits = edits_in(asked).expect("something else than an edit is asked");
    assert_eq!(edits[0].block, 1);
}

/// Of a line of the file the bytes count, and in a shorter one the cursor is on its last character.
#[test]
fn a_line_that_got_shorter_has_the_cursor_at_its_end() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![the_third()]);
    press(&mut view, "$ space z");
    assert_eq!(view.next_request(), Some(to_the_whole_file()));
    let shorter = WireBlock {
        text: "one\ntwo\ntö\nfour\n".to_string(),
        ..the_file()
    };

    view.take(the_whole_file_is_shown());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![shorter]));

    let head = view.selections()[0].head();
    assert_eq!((head.block, head.byte), (9, "one\ntwo\nt".len()));
}

/// The document may be read again before the core is asked, and it has the block further down then.
#[test]
fn a_document_that_is_read_before_the_core_is_asked_moves_the_line_too() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![the_third()]);
    press(&mut view, "space z");
    view.take(document_at(1, vec![part(1, 4, "three\n")]));
    assert_eq!(view.next_request(), Some(to_the_whole_file()));
    let longer = WireBlock {
        text: "new\none\ntwo\nthree\nfour\n".to_string(),
        lines: (1, 5),
        ..the_file()
    };

    view.take(the_whole_file_is_shown());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(2, vec![longer]));

    let head = view.selections()[0].head();
    assert_eq!((head.block, head.byte), (9, "new\none\ntwo\n".len()));
}

#[test]
fn with_no_cursor_it_cannot_run() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());

    press(&mut view, "space z");

    assert_eq!(view.status(), "whole_file cannot run now");
    assert_eq!(view.next_request(), None);
}

#[test]
fn an_operator_that_waits_gives_up_and_the_block_stays() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![the_third()]);

    press(&mut view, "d space z");

    assert_eq!(view.next_request(), None);
    assert_eq!(numbers(&view), [1]);
}
