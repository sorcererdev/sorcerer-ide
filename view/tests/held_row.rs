//! The list of a document's blocks changes, and the line that the person is on stays on its row of the screen: that of the
//! cursor, or with the cursor out of sight the first one that is seen. Nothing slides. Whoever changed the list, it is so.

mod support;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{brought, list_changed, list_changed_by, text_of_main};
use support::{Desk, block, document_at, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The agent of task 1, as the core names it.
const TASK_1: &str = "task 1  show the clock";

/// Block `number` with 40 lines, `<name> 1` and on.
fn long(number: u64, name: &str) -> WireBlock {
    let lines: String = (1..=40).map(|line| format!("{name} {line}\n")).collect();
    WireBlock {
        file: format!("src/{name}.rs"),
        ..block(number, &lines)
    }
}

/// A window of 10 rows over `blocks`, read when no list was told yet.
fn view_of(blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    view.take(document_at(0, blocks));
    view.take(Input::Resize { rows: 10 });
    view
}

/// The text of the row number `row` of the window.
fn text_on(frame: &Frame, row: usize) -> String {
    match &frame.rows[row] {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Header { text, .. } => text.clone(),
        Row::Gap | Row::Doing { .. } => String::new(),
    }
}

/// The rows from `row` on, as text.
fn texts_from(frame: &Frame, row: usize) -> Vec<String> {
    let rows = row..frame.rows.len();
    rows.map(|row| text_on(frame, row)).collect()
}

/// The row of the cursor, and the text there.
fn row_of_the_cursor(frame: &Frame) -> (usize, String) {
    let row = frame.cursor.as_ref().expect("the cursor is seen").row;
    (row, text_on(frame, row))
}

// The cursor is in sight

/// The cursor is on line 20 of the lower block, on row 4 of the window.
fn on_line_20_of_the_lower(blocks: Vec<WireBlock>) -> View {
    let mut view = view_of(blocks);
    press(&mut view, "G 2 0 k");
    view.take(Input::Wheel { rows: -3 });
    let (row, text) = row_of_the_cursor(&view.frame());
    assert_eq!((row, text.as_str()), (4, "below 20"));
    view
}

#[test]
fn a_block_taken_out_above_leaves_the_cursor_s_line_on_its_row() {
    for by in [None, Some(TASK_1)] {
        let mut view = on_line_20_of_the_lower(vec![long(1, "above"), long(2, "below")]);
        let before = view.frame();

        view.take(match by {
            Some(by) => list_changed_by(by, 1, &[2], Vec::new()),
            None => list_changed(1, &[2], Vec::new()),
        });

        let after = view.frame();
        assert_eq!(after.rows, before.rows, "{by:?}");
        assert_eq!(after.cursor, before.cursor, "{by:?}");
        assert_eq!(after.scrolled, before.scrolled, "{by:?}");
    }
}

#[test]
fn a_block_added_above_leaves_it_there_too() {
    let mut view = on_line_20_of_the_lower(vec![long(1, "above"), long(2, "below")]);
    let before = view.frame();

    let new = brought(long(3, "new"), TASK_1, Some(1), "reads the time");
    view.take(list_changed_by(TASK_1, 1, &[1, 3, 2], vec![new]));

    let after = view.frame();
    assert_eq!(after.rows, before.rows);
    assert_eq!(after.cursor, before.cursor);
    assert_eq!(after.scrolled, before.scrolled);
}

/// A push was missed, so the document is read again.
#[test]
fn a_document_that_is_read_again_leaves_it_there_too() {
    let mut view = on_line_20_of_the_lower(vec![long(1, "above"), long(2, "below")]);
    let before = view.frame();

    view.take(list_changed(2, &[3, 2], Vec::new()));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(2, vec![block(3, "new\n"), long(2, "below")]));

    let after = view.frame();
    assert_eq!(after.rows, before.rows);
    assert_eq!(after.cursor, before.cursor);
    assert_eq!(after.scrolled, before.scrolled);
}

/// There are not 4 rows above the line any more, so it goes up, as the window begins with the first row there is.
#[test]
fn a_line_with_too_few_rows_left_above_it_goes_up_no_further_than_it_must() {
    let mut view = view_of(vec![long(1, "above"), long(2, "below")]);
    press(&mut view, "G 3 9 k");
    view.take(Input::Wheel { rows: -6 });
    let row = row_of_the_cursor(&view.frame()).0;
    assert!(row > 2, "{row}");

    view.take(list_changed(1, &[2], Vec::new()));

    let after = view.frame();
    assert_eq!(row_of_the_cursor(&after), (1, "below 1".to_string()));
    assert_eq!(after.scrolled, view.frame().scrolled);
}

/// The new header and the gap above it go in over the line that the person types on.
#[test]
fn a_block_that_divides_while_typing_leaves_the_typed_line_on_its_row() {
    let lines: String = (1..=40)
        .map(|line| format!("        a({line});\n"))
        .collect();
    let rust =
        format!("impl X {{\n    fn now() {{\n    }}\n\n    fn below() {{\n{lines}    }}\n}}\n");
    let mut desk = Desk::on_nodes_of(&rust, &["fn now() {", "fn below() {"]);
    desk.view.take(Input::Resize { rows: 10 });
    desk.press("j o");
    let before = desk.view.frame();
    let row = row_of_the_cursor(&before).0;
    assert_eq!(row, 3);

    desk.press("f n space l a t e r ( ) space { }");
    desk.take_pushes_until_blocks(3);

    let after = desk.view.frame();
    let typed = "fn later() {}".to_string();
    assert_eq!(row_of_the_cursor(&after), (row, typed));
    assert_eq!(after.scrolled, before.scrolled);
}

// The cursor is out of sight

#[test]
fn with_the_cursor_out_of_sight_the_first_row_seen_stays() {
    let mut view = view_of(vec![long(1, "above"), long(2, "below"), long(3, "last")]);
    press(&mut view, "G");
    view.take(Input::Wheel { rows: -60 });
    let before = view.frame();
    assert_eq!(before.cursor, None);
    let first = text_on(&before, 1);
    assert!(first.starts_with("below"), "{first}");

    view.take(list_changed(1, &[2, 3], Vec::new()));
    assert_eq!(view.frame(), before_with_the_status_of(&view, &before));

    view.take(list_changed(2, &[4, 2, 3], vec![block(4, "new\n")]));
    assert_eq!(view.frame(), before_with_the_status_of(&view, &before));
}

/// The first rows that are seen are of a block that goes. The first that is left is where it was, and more of what is above
/// it comes in.
#[test]
fn where_the_first_rows_seen_go_the_next_one_stays() {
    let mut view = view_of(vec![long(1, "above"), long(2, "below"), long(3, "last")]);
    press(&mut view, "G");
    let is_seen = |view: &View| {
        let rows = texts_from(&view.frame(), 0);
        rows.iter().position(|text| text == "last 1")
    };
    while is_seen(&view) != Some(6) {
        view.take(Input::Wheel { rows: -1 });
    }
    assert_eq!(view.frame().cursor, None);
    let before = view.frame();

    view.take(list_changed(1, &[1, 3], Vec::new()));

    let after = view.frame();
    assert_eq!(texts_from(&after, 6), texts_from(&before, 6));
    assert_eq!(text_on(&after, 3), "above 40");
    assert_eq!(after.scrolled, before.scrolled);
}

// The block with the cursor goes

/// The cursor goes to the block in its place, and is seen.
#[test]
fn where_the_cursor_s_own_block_went_its_new_place_is_in_sight() {
    let mut view = on_line_20_of_the_lower(vec![long(1, "above"), long(2, "below")]);

    view.take(list_changed(1, &[1], Vec::new()));

    let after = view.frame();
    assert_eq!(row_of_the_cursor(&after).1, "above 1");
    assert_eq!(after.scrolled, view.frame().scrolled);
}

/// `before`, with the status that `view` has now: how many blocks there are.
fn before_with_the_status_of(view: &View, before: &Frame) -> Frame {
    Frame {
        status: view.frame().status,
        ..before.clone()
    }
}
