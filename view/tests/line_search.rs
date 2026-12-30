//! The list of the document's lines: which lines it has, which one is chosen, and where `enter` goes.

mod support;

use sorcerer_ide::protocol::messages::{WireBlock, WireBlockChange};
use sorcerer_ide_view::frame::{ChoiceIs, Choices};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, pushed, replacing};
use support::{
    Desk, anchor_and_head, block, document, head, lost_block, press, put_the_head_at, run,
    view_of_blocks_with_mapping,
};

const VIM: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The lines begin at 0, 9, 10, 21 and 32.
const LINES: &str = "one time\n\n  two Time\nthree four\ntime two\n";

fn view_of(text: &str) -> View {
    view_of_blocks(vec![block(1, text)])
}

fn view_of_blocks(blocks: Vec<WireBlock>) -> View {
    view_of_blocks_with_mapping(VIM, blocks)
}

/// 60 lines, `line 1` to `line 60`.
fn sixty_lines() -> String {
    (1..=60).map(|number| format!("line {number}\n")).collect()
}

fn choices(view: &View) -> Choices {
    view.frame().choices.expect("the list is open")
}

fn rows(view: &View) -> Vec<String> {
    let rows = choices(view).rows.into_iter();
    rows.map(|row| row.text).collect()
}

/// The text of the one row that is chosen.
fn chosen(view: &View) -> String {
    let rows = choices(view).rows.into_iter();
    let chosen: Vec<_> = rows.filter(|row| row.is == ChoiceIs::Chosen).collect();
    assert_eq!(chosen.len(), 1, "{chosen:?}");
    chosen[0].text.clone()
}

fn assert_closed(view: &View) {
    assert_eq!((view.frame().choices, view.frame().prompt), (None, None));
    assert_eq!(view.context("list"), Some("closed"));
}

// --- Which lines there are ---

#[test]
fn with_nothing_typed_all_lines_with_text_are_there() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s");
    assert_eq!(choices(&view).label, "lines: ");
    assert_eq!(view.frame().prompt_mark, "");
    assert_eq!(view.context("list"), Some("open"));
    assert_eq!(
        rows(&view),
        [
            "a.rs  1    one time",
            "a.rs  3    two Time",
            "a.rs  4    three four",
            "a.rs  5    time two",
        ]
    );
}

#[test]
fn a_line_has_every_word_that_is_typed_in_any_order() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t w o space t i");
    assert_eq!(rows(&view), ["a.rs  3    two Time", "a.rs  5    time two"]);
    press(&mut view, "space z");
    assert_eq!(rows(&view), [""; 0]);
}

#[test]
fn each_word_has_its_own_case() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t w o space T i");
    assert_eq!(rows(&view), ["a.rs  3    two Time"]);
}

/// The names of the files and the numbers of the lines are each as wide as the widest that is shown.
#[test]
fn the_rows_are_in_the_order_of_the_document_and_stand_in_columns() {
    let second = WireBlock {
        file: "src/longer.rs".to_string(),
        lines: (99, 100),
        ..block(2, "    self.time\n\tself.time = time;\n")
    };
    let mut view = view_of_blocks(vec![block(1, LINES), second]);
    press(&mut view, "space s s t i m e");
    assert_eq!(
        rows(&view),
        [
            "a.rs         1    one time",
            "a.rs         3    two Time",
            "a.rs         5    time two",
            "longer.rs   99    self.time",
            "longer.rs  100    self.time = time;",
        ]
    );
}

#[test]
fn a_block_with_no_text_has_no_lines() {
    let mut view = view_of_blocks(vec![lost_block(2)]);
    press(&mut view, "space s s o enter");
    assert_eq!(rows(&view), [""; 0]);
    press(&mut view, "escape");
    assert_closed(&view);
}

/// The blanks that a block hides are in no row, and so no word finds them.
#[test]
fn a_line_is_searched_as_it_is_drawn() {
    let mut desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    desk.press("space s s s e l f . enter");
    assert_eq!(
        desk.view.frame().cursor.map(|at| (at.row, at.column)),
        Some((2, 4))
    );
}

// --- The chosen line ---

#[test]
fn the_line_of_the_cursor_is_chosen_or_the_first_below_it() {
    for (at, expected) in [
        (3, "a.rs  1    one time"),
        (9, "a.rs  3    two Time"),
        (22, "a.rs  4    three four"),
    ] {
        let mut view = view_of(LINES);
        put_the_head_at(&mut view, at);
        press(&mut view, "space s s");
        assert_eq!(chosen(&view), expected);
    }
}

#[test]
fn what_is_typed_leaves_the_nearest_line_chosen() {
    let mut view = view_of(LINES);
    put_the_head_at(&mut view, 12);
    press(&mut view, "space s s f o");
    assert_eq!(chosen(&view), "a.rs  4    three four");
    press(&mut view, "backspace backspace");
    assert_eq!(chosen(&view), "a.rs  3    two Time");
    press(&mut view, "o n e");
    assert_eq!(chosen(&view), "a.rs  1    one time");
}

#[test]
fn the_choice_moves_over_the_lines_that_are_left_and_stops_at_the_ends() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t i m e");
    for (key, expected) in [
        ("ctrl-p", "a.rs  1    one time"),
        ("ctrl-n", "a.rs  3    two Time"),
        ("down", "a.rs  5    time two"),
        ("ctrl-n", "a.rs  5    time two"),
        ("up", "a.rs  3    two Time"),
    ] {
        press(&mut view, key);
        assert_eq!(chosen(&view), expected, "{key}");
    }
    press(&mut view, "enter");
    assert_eq!(head(&view), 16);
}

/// The list has 10 rows, the chosen one in the middle where there are lines on both sides.
#[test]
fn a_long_list_shows_the_lines_around_the_chosen_one() {
    let mut view = view_of(&sixty_lines());
    press(&mut view, "3 0 G space s s");
    assert_eq!(rows(&view).len(), 10);
    assert_eq!(rows(&view)[0], "a.rs  25    line 25");
    assert_eq!(chosen(&view), "a.rs  30    line 30");

    press(&mut view, "escape 5 8 G space s s");
    assert_eq!(rows(&view)[9], "a.rs  60    line 60");
    assert_eq!(chosen(&view), "a.rs  58    line 58");
    press(&mut view, "escape g g space s s");
    assert_eq!(rows(&view)[0], "a.rs   1    line 1");
    assert_eq!(chosen(&view), "a.rs   1    line 1");
}

// --- Accepting and giving up ---

#[test]
fn enter_goes_to_the_first_word_that_was_typed() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t w o space t i m e down enter");
    assert_closed(&view);
    assert_eq!(head(&view), 37);
}

#[test]
fn with_nothing_typed_enter_goes_to_the_first_character() {
    let mut view = view_of(LINES);
    press(&mut view, "j space s s enter");
    assert_eq!(head(&view), 12);
}

#[test]
fn enter_shows_the_line() {
    let mut view = view_of(&sixty_lines());
    press(&mut view, "space s s 5 5 enter");
    assert_eq!(head(&view), sixty_lines().find("55").unwrap());
    assert!(view.frame().cursor.is_some());
}

#[test]
fn enter_with_no_line_does_nothing() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s z enter");
    assert_eq!(view.frame().prompt.as_deref(), Some("z"));
    press(&mut view, "backspace enter");
    assert_closed(&view);
}

#[test]
fn escape_changes_nothing() {
    for last in ["escape", "backspace backspace"] {
        let mut view = view_of(&sixty_lines());
        press(&mut view, "/ n e space 4 enter 3 0 G v l");
        let before = view.frame();
        let selected = anchor_and_head(&view);
        press(&mut view, &format!("space s s 5 ctrl-n {last}"));
        assert_eq!(view.frame(), before, "{last}");
        assert_eq!(anchor_and_head(&view), selected);
    }
}

#[test]
fn in_a_visual_mode_the_line_is_extended_to() {
    let mut view = view_of(LINES);
    press(&mut view, "l v space s s f o u r enter");
    assert_eq!(anchor_and_head(&view), (1, 27));
    assert_eq!(view.context("mode"), Some("visual"));
}

/// What is typed after it is for the list, and is not run as commands.
#[test]
fn a_waiting_operator_is_given_up() {
    let mut desk = Desk::on_text(LINES);
    desk.press("d");
    run(&mut desk.view, "search_lines");
    desk.press("x enter");
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_eq!(desk.text(), LINES);
}

#[test]
fn it_cannot_run_while_a_prompt_is_open() {
    let mut view = view_of(LINES);
    press(&mut view, "/ t");
    run(&mut view, "search_lines");
    assert_eq!(view.status(), "search_lines cannot run now");
}

#[test]
fn going_to_a_line_is_no_change_to_repeat_or_undo() {
    let mut desk = Desk::on_text(LINES);
    desk.press("x space s s f o u r enter .");
    assert_eq!(
        desk.text(),
        LINES.replacen("one", "ne", 1).replace("four", "our")
    );
}

// --- While others change the document ---

fn by_an_agent(range: (usize, usize), text: &str) -> Input {
    pushed(WireBlockChange {
        author: "agent".to_string(),
        ..replacing(1, range, text)
    })
}

#[test]
fn the_rows_are_of_the_text_now_and_enter_goes_to_the_one_shown_as_chosen() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t i m e down");
    assert_eq!(chosen(&view), "a.rs  3    two Time");

    view.take(by_an_agent((0, 0), "new time\nnew\n"));

    assert_eq!(rows(&view)[0], "a.rs  1    new time");
    assert_eq!(chosen(&view), "a.rs  5    two Time");
    press(&mut view, "enter");
    assert_eq!(head(&view), 16 + 13);
}

#[test]
fn a_chosen_line_that_goes_leaves_the_one_below_it_chosen() {
    let mut view = view_of(LINES);
    press(&mut view, "space s s t i m e down");
    view.take(by_an_agent((10, 21), ""));
    assert_eq!(chosen(&view), "a.rs  4    time two");
}

#[test]
fn the_list_stays_open_when_the_document_has_other_blocks() {
    let mut view = view_of_blocks(vec![block(1, LINES), block(2, "time\n")]);
    press(&mut view, "space s s t i m e");
    view.take(list_changed(1, &[2], vec![]));
    assert_eq!(rows(&view), ["a.rs  1    time"]);
    view.take(document(vec![block(2, "time\n"), block(3, "a time\n")]));
    press(&mut view, "enter");
    assert_closed(&view);
}

#[test]
fn it_needs_no_core() {
    let mut desk = Desk::on_text(LINES);
    desk.lose_the_connection();
    press(&mut desk.view, "space s s f o u r enter");
    assert_eq!(head(&desk.view), 27);
}

#[test]
fn the_list_of_keys_gives_it_its_place() {
    let mut view = view_of(LINES);
    press(&mut view, "space ? space s s");
    assert_eq!(view.frame().keys, None);
    press(&mut view, "escape");
    assert!(view.frame().keys.is_some());
}
