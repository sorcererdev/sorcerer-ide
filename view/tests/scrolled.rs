//! How far the window was scrolled in all (`Frame::scrolled`): a person's movements count, and what moves the
//! window because the text or its room changed does not. Each window has 20 rows of text.

mod support;

use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::list_changed;
use support::{Chance, Desk, block, press, run, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `count` lines, `line 1` and on.
fn lines(count: usize) -> String {
    (1..=count).map(|line| format!("line {line}\n")).collect()
}

/// A view of one block of 100 lines: 101 rows with its header.
fn view_of_100_lines() -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &lines(100))])
}

/// The number of the line on row 1, the first below the header.
fn first_line(frame: &Frame) -> usize {
    match &frame.rows[1] {
        Row::Line { line, .. } => *line,
        other => panic!("not a line: {other:?}"),
    }
}

/// What the frame says it was scrolled, and the first line it shows.
fn scrolled_and_first_line(view: &View) -> (i64, usize) {
    let frame = view.frame();
    (frame.scrolled, first_line(&frame))
}

#[test]
fn a_half_window_down_counts_its_rows_and_one_up_takes_them_back() {
    let mut view = view_of_100_lines();
    assert_eq!(scrolled_and_first_line(&view), (0, 1));

    press(&mut view, "ctrl-d");
    assert_eq!(scrolled_and_first_line(&view), (10, 11));
    press(&mut view, "ctrl-d");
    assert_eq!(scrolled_and_first_line(&view), (20, 21));
    press(&mut view, "ctrl-u");
    assert_eq!(scrolled_and_first_line(&view), (10, 11));
}

#[test]
fn only_the_rows_really_moved_count_at_the_ends_of_the_document() {
    let mut view = view_of_100_lines();

    view.take(Input::Wheel { rows: 75 });
    view.take(Input::Wheel { rows: 75 });
    assert_eq!(scrolled_and_first_line(&view), (81, 82));
    view.take(Input::Wheel { rows: -500 });
    assert_eq!(scrolled_and_first_line(&view), (0, 1));
}

#[test]
fn a_motion_that_leaves_the_window_counts_and_one_within_it_does_not() {
    let mut view = view_of_100_lines();

    press(&mut view, "j");
    assert_eq!(view.frame().scrolled, 0);
    press(&mut view, "G");
    assert_eq!(view.frame().scrolled, 81);
}

#[test]
fn a_search_that_is_given_up_takes_its_rows_back() {
    let mut view = view_of_100_lines();

    for key in ["/", "9", "9"] {
        press(&mut view, key);
    }
    assert!(view.frame().scrolled > 0);
    press(&mut view, "escape");

    assert_eq!(scrolled_and_first_line(&view), (0, 1));
}

/// Line 20 comes onto the last row but one, and the window goes down by one to show it.
#[test]
fn a_line_begun_on_the_last_row_counts_nothing() {
    let mut desk = Desk::on_text(&lines(30));
    desk.press("1 9 G");
    assert_eq!(scrolled_and_first_line(&desk.view), (0, 1));

    desk.press("o");

    assert_eq!(scrolled_and_first_line(&desk.view), (0, 2));
}

/// The cursor keeps its line in the window, which goes down by the 30 lines that came in above it.
#[test]
fn text_that_comes_in_above_the_cursor_counts_nothing() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &lines(10))]);
    let taller = block(2, &lines(30));

    view.take(list_changed(1, &[2, 1], vec![taller]));
    let frame = view.frame();
    assert!(frame.cursor.is_some(), "the cursor stayed in the window");
    assert_ne!(first_line(&frame), 1);
    assert_eq!(frame.scrolled, 0);
}

#[test]
fn a_block_that_goes_and_pulls_the_window_back_counts_nothing() {
    let blocks = vec![block(1, &lines(30)), block(2, &lines(30))];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    press(&mut view, "G");
    let before = view.frame().scrolled;

    view.take(list_changed(1, &[1], Vec::new()));

    assert!(before > 0);
    assert_eq!(view.frame().scrolled, before);
}

/// The list takes most of the rows, and the cursor on the last one stays in sight.
#[test]
fn a_list_that_opens_and_a_new_size_count_nothing() {
    let mut view = view_of_100_lines();
    press(&mut view, "1");
    press(&mut view, "9");
    press(&mut view, "G");
    assert_eq!(scrolled_and_first_line(&view), (0, 1));

    run(&mut view, "show_keys");
    let (scrolled, line) = scrolled_and_first_line(&view);
    assert!(line > 1);
    assert_eq!(scrolled, 0);

    run(&mut view, "show_keys");
    view.take(Input::Resize { rows: 8 });
    assert_eq!(view.frame().scrolled, 0);
}

/// The wheel has left the definition, with the cursor in it, behind while the question about it was open. Once it
/// is gone the window goes back to where it was, to show the cursor there.
#[test]
fn a_definition_that_is_deleted_counts_nothing() {
    let above = "use a;\n".repeat(10);
    let below = "use b;\n".repeat(60);
    let mut desk = Desk::on_the_file(&format!("{above}fn one() {{\n    1;\n}}\n{below}"));
    desk.press("1 2 G space d");
    desk.view.take(Input::Wheel { rows: 40 });
    assert_eq!(scrolled_and_first_line(&desk.view), (40, 41));
    assert_eq!(desk.view.frame().cursor, None);

    desk.press("y");

    assert_eq!(desk.text(), format!("{above}{below}"));
    assert_eq!(scrolled_and_first_line(&desk.view), (40, 11));
}

#[test]
fn an_undo_that_goes_to_its_place_counts_nothing() {
    let mut desk = Desk::on_text(&lines(100));
    desk.press("d d G");
    let (scrolled, line) = scrolled_and_first_line(&desk.view);

    desk.press("u");

    let after = scrolled_and_first_line(&desk.view);
    assert!(after.1 < line);
    assert_eq!(after.0, scrolled);
}

// --- Random keys -----------------------------------------------------------------------------------

/// Keys that change no text. Each ends with every list and prompt closed.
const MOVES: [&str; 22] = [
    "j",
    "k",
    "8 j",
    "9 k",
    "w",
    "G",
    "g g",
    "2 0 G",
    "5 0 G",
    "ctrl-d",
    "ctrl-u",
    "4 ctrl-d",
    "/ 9 escape",
    "/ 4 4 4 escape",
    "/ 1 2 enter",
    "/ z z enter",
    "n",
    "N",
    "v 3 j escape",
    "space s s 7 enter",
    "space s s 3 3 escape escape",
    "space s s 9 down down enter",
];

const EDITS: [&str; 12] = [
    "o x escape",
    "O x escape",
    "i a b escape",
    "c c x escape",
    "d d",
    "5 d d",
    "d G",
    "d g g",
    "y y",
    "p",
    "P",
    "J",
];

const SEEDS: u64 = 40;

/// The count is what the first line has moved by, whatever moved it.
#[test]
fn whatever_a_person_moves_with_counts_the_rows_it_moved() {
    for seed in 0..SEEDS {
        let mut chance = Chance(seed);
        let mut desk = Desk::on_text(&lines(120));
        let mut story = Vec::new();
        for _ in 0..25 {
            let before = scrolled_and_first_line(&desk.view);
            if chance.is_one_in(5) {
                let rows = chance.below(60) as i32 - 30;
                story.push(format!("wheel {rows}"));
                desk.view.take(Input::Wheel { rows });
            } else {
                let keys = MOVES[chance.below(MOVES.len())];
                story.push(keys.to_string());
                desk.press(keys);
            }
            let after = scrolled_and_first_line(&desk.view);
            let moved_by = after.1 as i64 - before.1 as i64;
            assert_eq!(after.0 - before.0, moved_by, "seed {seed}: {story:?}");
        }
    }
}

#[test]
fn an_edit_with_the_cursor_in_sight_counts_nothing() {
    for seed in 0..SEEDS {
        let mut chance = Chance(seed);
        let mut desk = Desk::on_text(&lines(60));
        let mut story = Vec::new();
        for _ in 0..25 {
            let before = desk.view.frame();
            let is_an_edit = chance.is_one_in(2);
            let keys = match is_an_edit {
                true => EDITS[chance.below(EDITS.len())],
                false => MOVES[chance.below(MOVES.len())],
            };
            story.push(keys);
            desk.press(keys);
            if is_an_edit && before.cursor.is_some() {
                let scrolled = desk.view.frame().scrolled;
                assert_eq!(scrolled, before.scrolled, "seed {seed}: {story:?}");
            }
        }
    }
}
