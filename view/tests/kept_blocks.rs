//! What the window does with a block that an agent took out while the cursor was in it, with messages made by hand: what is
//! said, what moves, and what each key gives that is about the block. `taken_out.rs` has the race with a core.

mod support;

use sorcerer_ide::protocol::messages::{Request, WireBlock, WireBlockChange};
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{
    answered, brought, change, list_changed, list_changed_by, refused, turned, typed,
};
use support::tree::{asked, entry, folder, inside, rows};
use support::{block, document_at, press, run, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The agent of task 1, as the core names it.
const TASK_1: &str = "task 1  show the clock";

const NO_CHANGE: &str =
    "task 1 took this block out, so nothing in it can be changed: u brings it back";

/// Block `number` with 20 lines, `<name> 1` and on, of a file of its own.
fn long(number: u64, name: &str) -> WireBlock {
    let lines: String = (1..=20).map(|line| format!("{name} {line}\n")).collect();
    WireBlock {
        file: format!("src/{name}.rs"),
        ..block(number, &lines)
    }
}

fn three_blocks() -> Vec<WireBlock> {
    vec![long(1, "a"), long(2, "b"), long(3, "c")]
}

/// A window of 10 rows over `blocks`, with the cursor on the first line of block 2.
fn view_in_block_2(blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    view.take(document_at(0, blocks));
    view.take(Input::Resize { rows: 10 });
    while block_of_the_cursor(&view) != 2 {
        press(&mut view, "j");
    }
    view
}

/// The same once the agent of task 1 has taken block 2 out.
fn view_with_block_2_kept() -> View {
    let mut view = view_in_block_2(three_blocks());
    view.take(list_changed_by(TASK_1, 1, &[1, 3], Vec::new()));
    view
}

/// The only block of the document, once that agent has taken it out.
fn view_with_the_last_block_kept() -> View {
    let mut view = view_in_block_2(vec![long(2, "b")]);
    view.take(list_changed_by(TASK_1, 1, &[], Vec::new()));
    view
}

fn block_of_the_cursor(view: &View) -> u64 {
    view.selections()[0].head().block
}

fn numbers(view: &View) -> Vec<u64> {
    view.blocks().iter().map(|block| block.number).collect()
}

fn text_on(frame: &Frame, row: usize) -> String {
    match &frame.rows[row] {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Header { text, .. } => text.clone(),
        Row::Gap | Row::Doing { .. } => String::new(),
    }
}

/// The row of the cursor in the window, and the text there.
fn row_of_the_cursor(view: &View) -> (usize, String) {
    let frame = view.frame();
    let row = frame.cursor.as_ref().expect("the cursor is seen").row;
    (row, text_on(&frame, row))
}

fn headers(view: &View) -> Vec<String> {
    let frame = view.frame();
    let is_header = |row: &usize| matches!(frame.rows[*row], Row::Header { .. });
    let rows = (0..frame.rows.len()).filter(is_header);
    rows.map(|row| text_on(&frame, row)).collect()
}

/// Presses `keys` and gives the request that they lead to, which is not that of a key in the code.
fn asked_by(view: &mut View, keys: &str) -> Option<Request> {
    press(view, keys);
    view.next_request()
}

// What is said

#[test]
fn the_header_says_it_and_the_status_row_says_it_once() {
    let mut view = view_with_block_2_kept();

    let headers = headers(&view);
    let mut of_the_block = headers.iter().filter(|text| text.contains("src/b.rs"));
    let header = of_the_block.next().expect("the block has a header");
    assert!(header.contains("  taken out by task 1"), "{header}");
    assert_eq!(view.status(), "task 1 took out 1 block: u brings it back");

    // The document has two blocks: the one that is seen here is not among them.
    press(&mut view, "l");
    assert_eq!(view.status(), "main  2 blocks");
    press(&mut view, "x");
    assert_eq!(view.status(), NO_CHANGE);
    press(&mut view, "l");
    assert_eq!(view.status(), "main  2 blocks");
}

/// The agent had brought the block in the same step. An undo then may not show it again, so no key is named.
#[test]
fn no_key_is_named_for_a_block_that_the_agent_had_brought_itself() {
    let its_own = brought(long(2, "b"), TASK_1, Some(1), "reads the time");
    let mut view = view_in_block_2(vec![long(1, "a"), its_own, long(3, "c")]);
    view.take(list_changed_by(TASK_1, 1, &[1, 3], Vec::new()));
    assert_eq!(view.status(), "task 1 took out 1 block");

    press(&mut view, "x");

    assert_eq!(
        view.status(),
        "task 1 took this block out, so nothing in it can be changed"
    );
    assert_eq!(view.next_request(), None);
}

// What moves

#[test]
fn nothing_moves_as_it_is_taken_out() {
    let mut view = view_in_block_2(three_blocks());
    press(&mut view, "5 j");
    let before = view.frame();

    view.take(list_changed_by(TASK_1, 1, &[1, 3], Vec::new()));

    let after = view.frame();
    let but_for_headers = |frame: &Frame| {
        let rows = (0..frame.rows.len()).map(|row| text_on(frame, row));
        rows.filter(|text| !text.contains("src/"))
            .collect::<Vec<_>>()
    };
    assert_eq!(after.rows.len(), before.rows.len());
    assert_eq!(but_for_headers(&after), but_for_headers(&before));
    assert_eq!(after.cursor, before.cursor);
    assert_eq!(after.scrolled, before.scrolled);
}

/// `G` and `k` lead to the other blocks. The line that the cursor goes to is on the row where it is with the block there.
#[test]
fn the_line_that_the_cursor_leaves_it_for_does_not_jump() {
    for (keys, line) in [("1 9 j j", "c 1"), ("j k k", "a 20")] {
        let mut with_the_block = view_in_block_2(three_blocks());
        press(&mut with_the_block, keys);
        let expected = row_of_the_cursor(&with_the_block);
        assert_eq!(expected.1, line);

        let mut view = view_with_block_2_kept();
        press(&mut view, keys);

        assert_eq!(numbers(&view), [1, 3], "{keys}");
        assert_eq!(row_of_the_cursor(&view), expected, "{keys}");
    }
}

/// A person who only looks elsewhere is in it still.
#[test]
fn the_wheel_does_not_leave_it() {
    let mut view = view_with_block_2_kept();
    view.take(Input::Wheel { rows: 25 });
    assert_eq!(numbers(&view), [1, 2, 3]);
}

/// The anchor is in it, so it stays, and `escape` with the head in the next block leaves it.
#[test]
fn a_selection_that_reaches_into_it_keeps_it() {
    let mut view = view_with_block_2_kept();
    press(&mut view, "1 9 j v j");
    assert_eq!(block_of_the_cursor(&view), 3);
    assert_eq!(numbers(&view), [1, 2, 3]);

    press(&mut view, "escape");
    assert_eq!(numbers(&view), [1, 3]);
}

/// The `d` takes nothing from block 3 either, and what is typed next goes nowhere.
#[test]
fn an_edit_of_a_selection_that_reaches_into_it_leaves_the_cursor_there() {
    let mut view = view_with_block_2_kept();
    press(&mut view, "1 9 j v j c x");

    assert_eq!(view.next_request(), None);
    assert_eq!(block_of_the_cursor(&view), 2);
    assert_eq!(view.status(), NO_CHANGE);
}

/// A search goes elsewhere while it is typed and comes back with `escape`, so the block is there to come back to.
#[test]
fn a_search_that_is_given_up_comes_back_to_it() {
    let mut view = view_with_block_2_kept();
    press(&mut view, "/ c space 7");
    assert_eq!(block_of_the_cursor(&view), 3);
    assert_eq!(numbers(&view), [1, 2, 3]);

    press(&mut view, "escape");
    assert_eq!(block_of_the_cursor(&view), 2);
    press(&mut view, "/ c space 7 enter");
    assert_eq!(numbers(&view), [1, 3]);
}

/// Its text is read, searched and copied as any other.
#[test]
fn it_is_searched_and_copied() {
    let mut view = view_with_block_2_kept();
    press(&mut view, "/ b space 7 enter");
    assert_eq!(row_of_the_cursor(&view).1, "b 7");
    assert_eq!(numbers(&view), [1, 2, 3]);

    press(&mut view, "y y");
    let register = view.register().expect("a line is copied");
    assert_eq!(register.text, "b 7\n");
}

// The last block of the document

#[test]
fn the_start_page_comes_only_as_it_goes() {
    let mut view = view_with_the_last_block_kept();
    assert_eq!(view.frame().start_page, None);
    assert_eq!(numbers(&view), [2]);

    press(&mut view, "j k G g g");
    assert_eq!(view.frame().start_page, None, "it cannot be left");

    press(&mut view, "space x");
    assert_eq!(view.next_request(), None, "the core has no such block");
    assert!(view.frame().start_page.is_some());
}

#[test]
fn both_removals_of_the_person_take_it_off_the_screen() {
    for keys in ["space x", "space X"] {
        let mut view = view_with_the_last_block_kept();
        press(&mut view, keys);
        assert!(view.settled(), "{keys}");
        assert_eq!(numbers(&view), [0; 0], "{keys}");
    }
}

#[test]
fn space_x_beside_others_asks_nothing_and_takes_only_that_one() {
    let mut view = view_with_block_2_kept();
    assert_eq!(asked_by(&mut view, "space x"), None);
    assert_eq!(numbers(&view), [1, 3]);
}

// What the other keys give

/// The core has no such block to ask about. Each says why, and leaves the block and the text.
#[test]
fn what_is_about_the_block_is_not_asked() {
    for keys in ["space d", "space z"] {
        let mut view = view_with_block_2_kept();
        assert_eq!(asked_by(&mut view, keys), None, "{keys}");
        assert!(
            view.status().starts_with("task 1 took this block out"),
            "{keys}: {}",
            view.status()
        );
        assert_eq!(numbers(&view), [1, 2, 3], "{keys}");
    }
}

#[test]
fn the_history_opens_and_says_why_it_is_empty() {
    let mut view = view_with_block_2_kept();
    assert_eq!(asked_by(&mut view, "space h"), None);
    let panel = view.frame().panel.expect("the panel is open");
    assert!(panel.title.contains("taken out by task 1"), "{panel:?}");

    press(&mut view, "r");
    assert_eq!(view.next_request(), None);
}

/// The document has the other file and not this one.
#[test]
fn the_tree_marks_what_the_document_has() {
    let mut view = view_with_block_2_kept();
    run(&mut view, "tree");
    asked(&mut view);
    let files = vec![entry("a.rs", "file"), entry("b.rs", "file")];
    let root = folder("", vec![entry("src", "folder")]);
    view.take(inside(vec![root, folder("src", files)], vec![]));

    let rows = rows(&view);
    let row_of = |name: &str| rows.iter().find(|row| row.contains(name)).unwrap();
    let mark = |name: &str| row_of(name).replace(name, "");
    assert_ne!(mark("a.rs"), mark("b.rs"), "{rows:?}");
}

// What is told meanwhile

/// It is there again, and what is typed goes in, where the cursor was.
#[test]
fn an_undo_puts_the_block_back_under_the_cursor() {
    let mut view = view_with_block_2_kept();
    press(&mut view, "3 j l");
    let head = view.selections()[0].head();

    press(&mut view, "u x");
    assert!(matches!(view.next_request(), Some(Request::Undo { .. })));
    view.take(list_changed(2, &[1, 2, 3], vec![long(2, "b")]));
    view.take(answered(turned(Vec::new(), &[2], &[])));

    assert_eq!(view.selections()[0].head(), head);
    let Some(Request::TypeInBlocks { edits, .. }) = view.next_request() else {
        panic!("the `x` was let go");
    };
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].block, 2);
}

/// Another agent, or a person elsewhere, goes on with the list. The block stays below the one that it was below.
#[test]
fn it_stays_through_the_next_lists() {
    let mut view = view_with_block_2_kept();

    view.take(list_changed(2, &[3, 1], Vec::new()));
    assert_eq!(numbers(&view), [3, 1, 2]);
    view.take(list_changed_by("reviewer", 3, &[3], Vec::new()));
    assert_eq!(numbers(&view), [3, 2]);
    let headers = headers(&view).concat();
    assert!(headers.contains("taken out by task 1"), "{headers}");
}

/// A push was missed. The document that is read does not have the block, and nobody has left it.
#[test]
fn it_stays_through_a_document_that_is_read_again() {
    let mut view = view_with_block_2_kept();
    view.take(list_changed(3, &[1, 3], Vec::new()));
    assert!(view.next_request().is_some());

    view.take(document_at(3, vec![long(1, "a"), long(3, "c")]));

    assert_eq!(numbers(&view), [1, 2, 3]);
    assert_eq!(block_of_the_cursor(&view), 2);
}

/// The document is read as the agent takes the block out, and comes before the list that says so. It names nobody, and the
/// list is passed over then, as the document had what it tells.
#[test]
fn it_stays_where_the_document_says_first_that_it_went() {
    let mut view = view_in_block_2(three_blocks());
    view.take(list_changed(3, &[1, 2, 3], Vec::new()));
    assert!(view.next_request().is_some());
    press(&mut view, "x");

    view.take(document_at(3, vec![long(1, "a"), long(3, "c")]));
    view.take(list_changed_by(TASK_1, 3, &[1, 3], Vec::new()));
    press(&mut view, "x");

    assert_eq!(view.next_request(), None);
    assert_eq!(numbers(&view), [1, 2, 3]);
    assert_eq!(block_of_the_cursor(&view), 2);
    assert_eq!(
        view.status(),
        "this block was taken out, so nothing in it can be changed"
    );
    press(&mut view, "k");
    assert_eq!(numbers(&view), [1, 3]);
}

/// A window of the person's own, or an undo, took it out: the cursor goes to the block in its place, as it always did.
#[test]
fn a_list_that_names_no_agent_takes_the_block_at_once() {
    let mut view = view_in_block_2(three_blocks());
    view.take(list_changed(1, &[1, 3], Vec::new()));
    assert_eq!(numbers(&view), [1, 3]);
}

/// The letter was on its way as the block went, and the core made it. The rest is let go, also what the mode would make
/// commands of.
#[test]
fn letters_behind_one_that_was_made_are_let_go() {
    let mut view = view_in_block_2(vec![long(2, "b"), long(1, "a")]);
    press(&mut view, "i x");
    assert!(view.next_request().is_some());
    press(&mut view, "d d");
    let made = WireBlockChange {
        block: 2,
        ..change(1, 0, "x")
    };

    view.take(list_changed_by(TASK_1, 1, &[1], Vec::new()));
    view.take(typed(vec![made]));

    assert_eq!(view.next_request(), None);
    assert_eq!(numbers(&view), [2, 1]);
    assert_eq!(view.context("mode"), Some("insert"));
}

/// The refusal comes first, and says only that the block is gone. The list then says who took it out.
#[test]
fn a_refusal_before_the_list_gives_way_to_what_the_list_says() {
    let mut view = view_in_block_2(three_blocks());
    press(&mut view, "x");
    assert!(view.next_request().is_some());
    view.take(refused("no_such_block"));
    assert_eq!(
        view.status(),
        "the block is gone, and so are the keys typed after that"
    );

    view.take(list_changed_by(TASK_1, 1, &[1, 3], Vec::new()));

    assert_eq!(view.status(), "task 1 took out 1 block: u brings it back");
}
