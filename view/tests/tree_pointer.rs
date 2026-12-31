//! The mouse beside the tree of the files: a click on a row takes it, a click on the code closes the tree and puts the
//! cursor there, and the wheel moves what the pointer is over.
//!
//! In version A of `fixed_clock.rs` the function `at` is on lines 28 to 31 with its comment, and `now` on 35 to 37.

mod support;

use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::tree::{
    asked, definition, entry, fifty_files, file, folder, inside, open_the_tree_at_the_cursor,
    row_at_the_cursor, rows, side, the_root_has, view_with_the_tree,
};
use support::{Desk, head, press, run};

const NOW: &str = "fn now(&self) -> SystemTime {";

/// Clicks on the row of the tree that begins with `text`, blanks not counted.
fn click_on(desk: &mut Desk, text: &str) {
    click_with_the_reply_held(desk, text);
    desk.let_the_reply_come();
}

fn click_with_the_reply_held(desk: &mut Desk, text: &str) {
    let rows = rows(&desk.view);
    let is_it = |row: &String| row.trim_start().starts_with(text);
    let row = rows.iter().position(is_it).expect("the row is seen");
    desk.view.take(Input::ClickBeside { row });
}

fn places(view: &View) -> Vec<(usize, usize)> {
    view.blocks().iter().map(|block| block.lines).collect()
}

// --- A click on a row ----------------------------------------------------------------------------------

#[test]
fn a_click_on_a_definition_puts_it_in_the_document_and_another_takes_it_out() {
    let mut desk = Desk::on_nodes(&[NOW]);
    open_the_tree_at_the_cursor(&mut desk);
    assert_eq!(places(&desk.view), [(35, 37)]);

    click_on(&mut desk, "fn at");

    assert_eq!(places(&desk.view), [(35, 37), (28, 31)]);
    assert!(row_at_the_cursor(&desk.view).contains("fn at"));
    assert_eq!(desk.view.context("panel"), Some("tree"));

    click_on(&mut desk, "fn at");
    assert_eq!(places(&desk.view), [(35, 37)]);
}

#[test]
fn a_click_on_a_folder_opens_it() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.core.disk.write("docs/a.md", "# One\n");
    open_the_tree_at_the_cursor(&mut desk);

    click_on(&mut desk, "▸ docs");
    assert_eq!(rows(&desk.view)[..2], [" ▾ docs", "   ▸ a.md"]);
    assert_eq!(row_at_the_cursor(&desk.view), " ▾ docs");

    click_on(&mut desk, "▾ docs");
    assert_eq!(rows(&desk.view)[..2], [" ▸ docs", " ▾ src ◦"]);
}

/// The rows in it are not brought into sight, as they are for a key: they would take the folder from under the pointer.
#[test]
fn a_folder_that_a_click_opens_stays_under_the_pointer() {
    let has = || vec![folder("z", vec![entry("a", "file"), entry("b", "file")])];
    let mut entries = vec![entry("z", "folder")];
    entries.extend(fifty_files());
    entries.rotate_left(1);
    let mut view = view_with_the_tree();
    the_root_has(&mut view, entries);
    press(&mut view, "G");
    assert_eq!(rows(&view)[19], " ▸ z");

    view.take(Input::ClickBeside { row: 19 });
    assert_eq!(asked(&mut view), (vec!["z".to_string()], vec![]));
    view.take(inside(has(), vec![]));
    assert_eq!(rows(&view)[19], " ▾ z");

    view.take(Input::ClickBeside { row: 19 });
    assert_eq!(rows(&view)[19], " ▸ z");
    view.take(Input::ClickBeside { row: 19 });
    assert_eq!(rows(&view)[19], " ▾ z", "also with its rows known");

    press(&mut view, "h l");
    assert_eq!(rows(&view)[17], " ▾ z", "a key shows what is in it");
}

#[test]
fn a_click_below_the_last_row_does_nothing() {
    let mut desk = Desk::on_nodes(&[NOW]);
    open_the_tree_at_the_cursor(&mut desk);
    let before = desk.view.frame();

    let row = rows(&desk.view).len();
    desk.view.take(Input::ClickBeside { row });
    desk.let_the_reply_come();

    assert_eq!(desk.view.frame(), before);
}

/// The click is on what was seen under the pointer, wherever that is once the click has its turn.
#[test]
fn a_click_behind_a_folder_that_opens_is_on_the_row_that_was_clicked() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "folder"), entry("b.rs", "file")]);
    press(&mut view, "l");
    assert_eq!(asked(&mut view), (vec!["a".to_string()], vec![]));

    view.take(Input::ClickBeside { row: 1 });
    view.take(inside(vec![folder("a", vec![entry("c", "file")])], vec![]));

    assert_eq!(rows(&view), [" ▾ a", "   ▸ c", " ▾ b.rs"]);
    assert_eq!(row_at_the_cursor(&view), " ▾ b.rs");
}

#[test]
fn a_click_on_a_row_that_is_gone_since_does_nothing() {
    let has = |name| vec![file("a.rs", "listed", vec![definition(name, (1, 1))])];
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a.rs", "file"), entry("z", "folder")]);
    press(&mut view, "l");
    assert_eq!(asked(&mut view), (vec![], vec!["a.rs".to_string()]));
    view.take(inside(vec![], has("old")));
    press(&mut view, "r");
    asked(&mut view);

    press(&mut view, "G l");
    view.take(Input::ClickBeside { row: 1 });
    view.take(inside(vec![], has("new")));
    assert_eq!(asked(&mut view), (vec!["z".to_string()], vec![]));
    view.take(inside(vec![folder("z", vec![entry("b", "file")])], vec![]));

    assert_eq!(row_at_the_cursor(&view), " ▾ z");
    assert!(rows(&view)[1].ends_with(" fn new"));
}

#[test]
fn a_click_in_line_is_on_its_definition_also_when_one_of_its_name_came_above() {
    let new = |hash: &str, line| {
        let mut new = definition("new", (line, line));
        new.node.hash = hash.to_string();
        new
    };
    let has = |definitions| inside(vec![], vec![file("a.rs", "listed", definitions)]);
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a.rs", "file"), entry("z", "folder")]);
    press(&mut view, "l");
    asked(&mut view);
    view.take(has(vec![new("one", 1)]));
    press(&mut view, "r");
    asked(&mut view);

    press(&mut view, "G l");
    view.take(Input::ClickBeside { row: 1 });
    view.take(has(vec![new("above", 1), new("one", 2)]));
    asked(&mut view);
    view.take(inside(vec![folder("z", vec![])], vec![]));

    assert_eq!(view.status(), "a.rs  fn new  line 2");
}

/// The mouse needs no keys pressed first, and a sequence of keys that has begun is given up for it.
#[test]
fn a_click_ends_the_keys_that_have_begun() {
    let mut desk = Desk::on_nodes(&[NOW]);
    open_the_tree_at_the_cursor(&mut desk);
    desk.press("g");

    click_on(&mut desk, "fn at");

    assert_eq!(desk.view.pending_keys(), "");
    assert_eq!(places(&desk.view).len(), 2);
}

// --- On the code ---------------------------------------------------------------------------------------

#[test]
fn a_click_on_the_text_closes_the_tree_and_puts_the_cursor_there() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("v");
    desk.press("space e");
    let mut beside = Desk::on_version_a().at(1033);
    let pointer = Pointer { row: 5, column: 3 };

    desk.view.take(Input::Click(pointer));
    beside.view.take(Input::Click(pointer));

    assert_eq!(desk.view.frame().side, None);
    assert_eq!(head(&desk.view), head(&beside.view));
    assert_eq!(desk.view.context("mode"), Some("normal"));
    desk.press("l");
    assert_eq!(
        head(&desk.view),
        head(&beside.view) + 1,
        "the text has the keys"
    );
}

/// The line that was clicked has other rows once the text has the whole width, and stays under the pointer.
#[test]
fn the_line_that_was_clicked_stays_on_its_row() {
    let long = format!("// {}\n", "a word or two ".repeat(8));
    let mut desk = Desk::on_text(&format!("{}one\ntwo\n", long.repeat(4)));
    desk.view.take(Input::Resize { rows: 6 });
    desk.view.take(Input::Width { columns: 100 });
    desk.press("G space e");
    let shown = desk.view.frame().rows.len();

    let pointer = Pointer {
        row: shown - 1,
        column: 1,
    };
    desk.view.take(Input::Click(pointer));

    let cursor = desk.view.frame().cursor.expect("the text has it");
    assert_eq!((cursor.row, cursor.column), (shown - 1, 1));
}

#[test]
fn a_drag_on_the_text_selects_nothing_while_the_tree_is_open() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("space e");
    let before = desk.view.selections().to_vec();

    desk.view.take(Input::Drag(Pointer { row: 5, column: 3 }));

    assert_eq!(desk.view.selections(), before);
    assert_eq!(desk.view.context("panel"), Some("tree"));
}

#[test]
fn a_click_in_the_review_panel_is_still_cancel() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("space r");
    let before = desk.view.frame();

    desk.view.take(Input::Click(Pointer { row: 5, column: 3 }));
    desk.view.take(Input::ClickBeside { row: 0 });

    assert_eq!(desk.view.frame(), before);
}

// --- The wheel -----------------------------------------------------------------------------------------

#[test]
fn the_wheel_over_the_tree_scrolls_the_tree_and_over_the_text_the_text() {
    let mut desk = Desk::on_version_a().at(0);
    for number in 0..30 {
        desk.core.disk.write(&format!("a/{number:02}.txt"), "one\n");
    }
    open_the_tree_at_the_cursor(&mut desk);
    click_on(&mut desk, "▸ a");
    let (tree, text) = (side(&desk.view), desk.view.frame().rows);

    desk.view.take(Input::Wheel { rows: 3 });
    assert_eq!(side(&desk.view), tree);
    let scrolled = desk.view.frame().rows;
    // The header stays at the top.
    assert_eq!(scrolled[1..10], text[4..13]);

    desk.view.take(Input::WheelBeside { rows: 2 });
    assert_eq!(side(&desk.view).rows[..10], tree.rows[2..12]);
    assert_eq!(row_at_the_cursor(&desk.view), rows(&desk.view)[0]);
    assert_eq!(desk.view.frame().rows, scrolled);
}

/// It changes only what is shown. Over the tree it takes the cursor along, which says what the next key is for.
#[test]
fn the_wheel_over_the_text_does_not_wait_and_over_the_tree_it_has_its_turn() {
    let mut desk = Desk::on_version_a().at(0);
    for number in 0..30 {
        desk.core.disk.write(&format!("z{number:02}.txt"), "one\n");
    }
    open_the_tree_at_the_cursor(&mut desk);
    let (tree, text) = (rows(&desk.view), desk.view.frame().rows);
    click_with_the_reply_held(&mut desk, "fn now");

    desk.view.take(Input::Wheel { rows: 3 });
    desk.view.take(Input::WheelBeside { rows: 2 });
    assert_ne!(desk.view.frame().rows, text);
    assert_eq!(rows(&desk.view), tree);

    desk.let_the_reply_come();
    assert_eq!(rows(&desk.view)[0], tree[2]);
}

#[test]
fn the_wheel_that_was_over_a_tree_now_closed_moves_nothing() {
    let mut desk = Desk::on_version_a().at(0);
    let before = desk.view.frame();

    desk.view.take(Input::WheelBeside { rows: 3 });
    desk.view.take(Input::ClickBeside { row: 3 });

    assert_eq!(desk.view.frame(), before);
}

#[test]
fn an_action_asked_for_by_name_has_no_row_at_the_pointer() {
    let mut desk = Desk::on_version_a().at(0);
    open_the_tree_at_the_cursor(&mut desk);

    run(&mut desk.view, "row_at_pointer");

    assert!(desk.view.status().contains("row_at_pointer"));
}
