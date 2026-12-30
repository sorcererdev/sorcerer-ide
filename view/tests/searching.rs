//! Finding a text in the document: `/` finds it as it is typed, `n` and `N` go on from match to match, and
//! `escape` gives a search up, or clears the marks of one that was accepted.

#![expect(
    clippy::single_range_in_vec_init,
    reason = "a line with one match has one range of columns"
)]

mod support;

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireBlock, WireBlockChange};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::layout::{Arrival, DocumentLayout};
use sorcerer_ide_view::selections::matches::Sought;
use sorcerer_ide_view::view::View;
use support::by_hand::{change, list_changed, pushed, refused, replacing};
use support::{
    Clipboard, Desk, anchor_and_head, block, document, head, press, put_the_head_at, run,
    view_of_blocks_with_mapping,
};

const VIM: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `ab` is at 0, 6 and 12, and in capitals at 9.
const THREE: &str = "ab cd\nab AB\nab\n";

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

/// The columns of the matches in each line shown, and which of them has the cursor.
type Marks = Vec<(Vec<Range<usize>>, Option<Range<usize>>)>;

fn marks(view: &View) -> Marks {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line {
            found, found_here, ..
        } => Some((found, found_here)),
        Row::Gap | Row::Header { .. } => None,
    })
    .collect()
}

/// How many matches are marked in the rows shown.
fn count_of_marks(view: &View) -> usize {
    marks(view).iter().map(|(found, _)| found.len()).sum()
}

fn first_line_shown(view: &View) -> usize {
    let rows = view.frame().rows.into_iter();
    let mut numbers = rows.filter_map(|row| match row {
        Row::Line { line, .. } => Some(line),
        Row::Gap | Row::Header { .. } => None,
    });
    numbers.next().unwrap()
}

// --- What matches ---

/// The bytes of `line` that match `sought`.
fn found_in(sought: &str, line: &str) -> Vec<Range<usize>> {
    Sought::of(sought).unwrap().stretches_in(line).collect()
}

#[test]
fn small_letters_match_any_case_and_a_capital_only_itself() {
    assert_eq!(found_in("ab", "ab AB Ab"), [0..2, 3..5, 6..8]);
    assert_eq!(found_in("Ab", "ab AB Ab"), [6..8]);
}

#[test]
fn matches_do_not_share_a_character() {
    assert_eq!(found_in("aa", "aaaa"), [0..2, 2..4]);
    assert_eq!(found_in("aa", "aaa"), [0..2]);
}

#[test]
fn what_is_looked_for_is_plain_text() {
    assert_eq!(found_in(".*", "a.b .*"), [4..6]);
    assert_eq!(found_in("a b", "a  b a b"), [5..8]);
}

/// `İ` has two bytes and its small form three, so a match goes by the letters of the line and not by those of the
/// line in small letters.
#[test]
fn a_letter_whose_small_form_is_longer_does_not_shift_a_match() {
    assert_eq!(found_in("x", "İİx"), [4..5]);
    assert_eq!(found_in("é", "aÉ"), [1..3]);
}

#[test]
fn an_empty_text_is_nothing_to_look_for() {
    assert_eq!(Sought::of(""), None);
}

// --- While it is typed ---

#[test]
fn every_match_is_marked_and_the_cursor_shows_the_first_from_where_it_was() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 3);

    press(&mut view, "/ a");
    assert_eq!(head(&view), 6);
    press(&mut view, "b");

    assert_eq!(
        marks(&view),
        [
            (vec![0..2], None),
            (vec![0..2, 3..5], Some(0..2)),
            (vec![0..2], None)
        ]
    );
    assert_eq!(view.frame().prompt.as_deref(), Some("ab"));
    assert_eq!(view.frame().prompt_mark, "/");
}

#[test]
fn a_match_that_the_cursor_is_at_is_the_first() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 6);
    press(&mut view, "/ a b");
    assert_eq!(head(&view), 6);
}

/// A tab goes on to the next stop of 4, so the columns of a match depend on all that is before it.
#[test]
fn each_match_of_a_line_has_the_columns_it_is_drawn_at() {
    let mut view = view_of("a\tab\té ab\tab\n");
    press(&mut view, "/ a b");
    let found = vec![4..6, 10..12, 16..18];
    assert_eq!(marks(&view), [(found.clone(), Some(4..6))]);
    press(&mut view, "enter n");
    assert_eq!(marks(&view), [(found, Some(10..12))]);
}

#[test]
fn the_search_goes_round_the_end() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 13);
    press(&mut view, "/ c");
    assert_eq!(head(&view), 3);
}

/// The place is found from where the person was, and not from where the letters before have brought the cursor.
#[test]
fn a_letter_taken_out_again_goes_back_to_the_match_before() {
    let mut view = view_of("x\naa\nab\n");
    press(&mut view, "/ a");
    assert_eq!(head(&view), 2);
    press(&mut view, "b");
    assert_eq!(head(&view), 5);
    press(&mut view, "backspace");
    assert_eq!(head(&view), 2);
}

#[test]
fn with_no_match_or_nothing_typed_the_cursor_is_where_it_was() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 3);
    press(&mut view, "/ a");
    assert_eq!(head(&view), 6);

    press(&mut view, "z");
    assert_eq!((head(&view), count_of_marks(&view)), (3, 0));
    press(&mut view, "backspace backspace");
    assert_eq!((head(&view), count_of_marks(&view)), (3, 0));
    assert_eq!(view.context("prompt"), Some("open"));
}

#[test]
fn a_match_out_of_sight_is_shown_and_escape_brings_the_window_back() {
    let mut view = view_of(&sixty_lines());
    run(&mut view, "extend half_window_down");
    let before = (view.frame(), anchor_and_head(&view));

    press(&mut view, "/ 5 5");
    assert!(first_line_shown(&view) > 30);
    press(&mut view, "z");
    assert_eq!(view.frame().rows, before.0.rows);
    press(&mut view, "backspace escape");

    assert_eq!((view.frame(), anchor_and_head(&view)), before);
}

#[test]
fn backspace_on_the_empty_line_goes_back_too() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 3);
    let before = view.frame();
    press(&mut view, "/ a backspace backspace");
    assert_eq!(view.frame(), before);
}

#[test]
fn escape_brings_the_marks_of_the_search_before_back() {
    let mut view = view_of(THREE);
    press(&mut view, "/ c enter");
    let before = marks(&view);
    press(&mut view, "/ a b");
    assert_eq!(count_of_marks(&view), 4);
    press(&mut view, "escape");
    assert_eq!(marks(&view), before);
}

#[test]
fn the_clipboards_first_line_goes_into_the_search() {
    let mut view = view_of(THREE);
    let mut clipboard = Clipboard::holding("cd\nmore");
    clipboard.press(&mut view, "/ cmd-v");
    assert_eq!(view.frame().prompt.as_deref(), Some("cd"));
    assert_eq!(head(&view), 3);
}

/// The hidden blanks of an indented block are not drawn, so nobody can look for them.
#[test]
fn blanks_that_are_hidden_are_not_found() {
    let mut view = view_of("    a b\n    c\n");
    press(&mut view, "/ space");
    assert_eq!(marks(&view), [(vec![1..2], Some(1..2)), (vec![], None)]);
    assert_eq!(head(&view), 5);
}

#[test]
fn matches_are_found_in_every_block() {
    let mut view = view_of_blocks(vec![block(1, "ab\n"), block(2, "c ab\n")]);
    press(&mut view, "/ a b enter");
    assert_eq!(view.status(), "1 of 2");
    press(&mut view, "n");
    assert_eq!(view.selections()[0].head().block, 2);
    assert_eq!((head(&view), view.status().as_ref()), (2, "2 of 2"));
}

#[test]
fn a_search_in_a_document_with_no_text_closes_again() {
    let mut view = view_of_blocks(vec![]);
    press(&mut view, "/ x");
    assert_eq!(view.frame().prompt.as_deref(), Some("x"));
    press(&mut view, "escape / d d enter");
    assert_eq!(view.status(), "no match");
    assert_eq!(view.context("prompt"), Some("closed"));
}

// --- Accepting ---

#[test]
fn enter_stays_at_the_match_and_says_which_it_is() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 3);
    press(&mut view, "/ a b enter");
    assert_eq!((head(&view), view.status().as_ref()), (6, "2 of 4"));
    assert_eq!(view.context("prompt"), Some("closed"));
    assert_eq!(count_of_marks(&view), 4);
}

#[test]
fn enter_with_no_match_says_so_and_goes_nowhere() {
    let mut view = view_of(THREE);
    put_the_head_at(&mut view, 3);
    press(&mut view, "/ z enter");
    assert_eq!((head(&view), view.status().as_ref()), (3, "no match"));
}

#[test]
fn enter_on_an_empty_line_searches_for_the_last_text_from_the_cursor() {
    let mut view = view_of(THREE);
    press(&mut view, "/ enter");
    assert_eq!((head(&view), view.context("prompt")), (0, Some("closed")));

    press(&mut view, "/ a b enter escape w");
    assert_eq!((head(&view), count_of_marks(&view)), (3, 0));
    press(&mut view, "/ enter");
    assert_eq!((head(&view), view.status().as_ref()), (6, "2 of 4"));
    assert_eq!(count_of_marks(&view), 4);
}

// --- Going on ---

#[test]
fn n_and_shift_n_go_to_the_next_and_the_previous_and_round_the_ends() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter");
    for (keys, at, said) in [
        ("n", 6, "2 of 4"),
        ("2 n", 12, "4 of 4"),
        ("n", 0, "1 of 4"),
        ("N", 12, "4 of 4"),
        ("3 N", 0, "1 of 4"),
        ("9 n", 6, "2 of 4"),
    ] {
        press(&mut view, keys);
        assert_eq!((head(&view), view.status().as_ref()), (at, said), "{keys}");
    }
}

#[test]
fn from_inside_a_match_the_one_before_is_its_start() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter n l");
    assert_eq!(head(&view), 7);
    press(&mut view, "N");
    assert_eq!(head(&view), 6);
    press(&mut view, "l n");
    assert_eq!(head(&view), 9);
}

#[test]
fn between_two_matches_each_way_has_its_own() {
    let mut view = view_of("ab cd ab\n");
    press(&mut view, "/ a b enter w n");
    assert_eq!(head(&view), 6);
    press(&mut view, "N w N");
    assert_eq!(head(&view), 0);
}

#[test]
fn the_only_match_is_the_next_and_the_previous() {
    let mut view = view_of("a cd e\n");
    press(&mut view, "/ c d enter");
    for keys in ["n", "N", "3 n"] {
        press(&mut view, keys);
        assert_eq!((head(&view), view.status().as_ref()), (2, "1 of 1"));
    }
}

#[test]
fn the_number_of_the_match_is_said_until_the_next_key() {
    let mut view = view_of(THREE);
    let before = view.status().to_string();
    press(&mut view, "/ a b enter l");
    assert_eq!(view.status(), before);
}

#[test]
fn a_refusal_is_said_and_not_the_number_of_the_match() {
    for keys in ["/ a b enter x n", "x / a enter"] {
        let mut view = view_of(THREE);
        press(&mut view, keys);
        view.next_request().unwrap();
        view.take(refused("block_not_shown"));
        assert_eq!(view.status(), "no.", "{keys}");
        // Pressed once that could be read, the next key takes it away.
        press(&mut view, "n");
        assert!(view.status().ends_with(" of 4"), "{}", view.status());
    }
}

/// The number is of the matches there are now, whoever took some out.
#[test]
fn the_number_of_the_match_goes_with_the_text() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter");
    view.take(by_an_agent_as(1, (6, 12), ""));
    let shown = |view: &View| (view.status().to_string(), count_of_marks(view));
    assert_eq!(shown(&view), ("1 of 2".to_string(), 2));

    // The match with the cursor goes, and another is left.
    view.take(by_an_agent_as(2, (0, 2), ""));
    assert_eq!(shown(&view), ("main  1 block".to_string(), 1));
    view.take(by_an_agent_as(3, (4, 6), ""));
    assert_eq!(shown(&view), ("no match".to_string(), 0));
}

#[test]
fn a_key_that_waits_in_line_takes_the_number_of_the_match_away() {
    let mut desk = Desk::on_text(THREE);
    let before = desk.view.status().to_string();
    desk.press_with_the_reply_held("x / a b enter x");
    desk.let_the_reply_come();
    assert_eq!(count_of_marks(&desk.view), 2);
    assert_eq!(desk.view.status(), before);
}

#[test]
fn before_any_search_there_is_no_next_match() {
    let mut view = view_of(THREE);
    press(&mut view, "n");
    assert_eq!((head(&view), count_of_marks(&view)), (0, 0));
    run(&mut view, "move next_match");
    assert_eq!(view.status(), "move next_match cannot run now");
}

#[test]
fn in_a_visual_mode_a_search_and_its_next_extend() {
    for (mode, letter) in [("visual", "v"), ("visual_line", "V")] {
        let mut view = view_of(THREE);
        press(&mut view, &format!("l {letter} / a"));
        assert_eq!(anchor_and_head(&view), (1, 6));
        press(&mut view, "b enter");
        assert_eq!(anchor_and_head(&view), (1, 6));
        press(&mut view, "2 n");
        assert_eq!(anchor_and_head(&view), (1, 12));
        assert_eq!(view.context("mode"), Some(mode));

        press(&mut view, "/ c d escape");
        assert_eq!(anchor_and_head(&view), (1, 12));
    }
}

/// `d /` takes nothing. The letters after it are looked for and are not run as commands.
#[test]
fn a_waiting_operator_is_given_up() {
    let mut desk = Desk::on_text(THREE);
    desk.press("/ a b enter d n");
    assert_eq!((desk.text().as_str(), head(&desk.view)), (THREE, 0));
    assert_eq!(desk.view.context("waiting"), Some("nothing"));

    desk.press("d / c x");
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("cx"));
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    desk.press("escape");
    assert_eq!(desk.text(), THREE);
}

// --- The marks ---

#[test]
fn escape_clears_the_marks_and_n_brings_them_back() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter escape");
    assert_eq!((head(&view), count_of_marks(&view)), (0, 0));
    press(&mut view, "n");
    assert_eq!((head(&view), count_of_marks(&view)), (6, 4));
}

#[test]
fn escape_clears_the_marks_only_when_nothing_else_is_to_give_up() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter");
    for keys in [
        "d escape",
        "3 escape",
        "\" + escape",
        "\" escape",
        "v escape",
        "g escape",
    ] {
        press(&mut view, keys);
        assert_eq!(count_of_marks(&view), 4, "{keys}");
    }
    press(&mut view, "space ? escape");
    assert_eq!((view.frame().keys, count_of_marks(&view)), (None, 4));
    // A motion has no use for the register, and nothing waits after it.
    press(&mut view, "\" + l escape");
    assert_eq!(count_of_marks(&view), 0);
}

#[test]
fn a_search_is_no_change_to_undo_or_to_repeat() {
    let mut desk = Desk::on_text("ab cd\nab\n");
    desk.press("x / a b enter .");
    assert_eq!(desk.text(), "b cd\nb\n");
    desk.press("/ c enter n u");
    assert_eq!(desk.text(), "b cd\nab\n");
}

#[test]
fn the_marks_are_those_of_the_text_as_it_is_edited() {
    let mut desk = Desk::on_text(THREE);
    desk.press("/ a b enter x");
    assert_eq!(marks(&desk.view)[0], (vec![], None));
    desk.press("i a");
    assert_eq!(marks(&desk.view)[0].0, [0..2]);
    desk.press("escape u u");
    assert_eq!(count_of_marks(&desk.view), 4);
}

#[test]
fn what_an_agent_changes_is_searched_again() {
    let mut view = view_of(THREE);
    press(&mut view, "/ a b enter");
    view.take(pushed(change(1, 6, "ab ")));
    assert_eq!(count_of_marks(&view), 5);
    press(&mut view, "3 n");
    assert_eq!(view.status(), "4 of 5");
}

/// A block that is lost shows the text it had, and that is searched. One that never had a text has no match.
#[test]
fn a_block_out_of_date_is_searched_in_the_text_it_shows() {
    let mut view = view_of_blocks(vec![block(1, THREE)]);
    let lost = WireBlock {
        state: "unreadable".to_string(),
        text: String::new(),
        ..block(1, THREE)
    };
    view.take(document(vec![lost, support::lost_block(2)]));
    press(&mut view, "/ a b enter");
    assert_eq!(
        (view.status().as_ref(), count_of_marks(&view)),
        ("1 of 4", 4)
    );
}

// --- While others change the document ---

fn by_an_agent(range: (usize, usize), text: &str) -> Input {
    by_an_agent_as(1, range, text)
}

/// The same as change `number` of the file, for one that comes after others.
fn by_an_agent_as(number: u64, range: (usize, usize), text: &str) -> Input {
    pushed(WireBlockChange {
        author: "agent".to_string(),
        ..replacing(number, range, text)
    })
}

/// The text of the line that the cursor is on, in the first block.
fn line_of_the_head(view: &View) -> String {
    let text = &view.blocks()[0].text;
    let start = text[..head(view)].rfind('\n').map_or(0, |at| at + 1);
    text[start..].lines().next().unwrap().to_string()
}

/// The cursor and the window go back to the same text, which is 3 lines further down by then.
#[test]
fn escape_goes_back_to_the_same_text_after_a_change_above_it() {
    let mut view = view_of(&sixty_lines());
    run(&mut view, "move half_window_down");
    let line = line_of_the_head(&view);
    let (cursor, first) = (view.frame().cursor, first_line_shown(&view));

    press(&mut view, "/ 5 5");
    view.take(by_an_agent((0, 0), "new\nnew\nnew\n"));
    assert_eq!(line_of_the_head(&view), "line 55");
    press(&mut view, "escape");

    assert_eq!(line_of_the_head(&view), line);
    assert_eq!(view.frame().cursor, cursor);
    assert_eq!(first_line_shown(&view), first + 3);
}

#[test]
fn a_match_that_comes_while_the_search_is_typed_is_gone_to() {
    let mut view = view_of("x\nab\n");
    press(&mut view, "/ a b");
    view.take(by_an_agent((1, 1), " ab"));
    assert_eq!((head(&view), count_of_marks(&view)), (2, 2));
}

/// The line goes in between the first line of the window and the cursor, which stays in sight as it does with no
/// search.
#[test]
fn escape_leaves_the_cursor_in_the_window_after_a_change_below_its_top() {
    for keys in ["/ 5 escape", "/ z z escape", "space s s 5 escape"] {
        let mut view = view_of(&sixty_lines());
        press(&mut view, "3 0 G");
        let (begun_with, escape) = keys.rsplit_once(' ').unwrap();
        press(&mut view, begun_with);
        view.take(by_an_agent((140, 140), "new\n"));
        press(&mut view, escape);

        let mut with_no_search = view_of(&sixty_lines());
        press(&mut with_no_search, "3 0 G");
        with_no_search.take(by_an_agent((140, 140), "new\n"));
        assert!(with_no_search.frame().cursor.is_some());
        assert_eq!(view.frame(), with_no_search.frame(), "{keys}");
    }
}

/// A cursor that rests on the last character goes back to the one before it when that is taken out, and stays there
/// when text comes behind it. So it is during a search too.
#[test]
fn escape_goes_back_to_where_the_cursor_would_be_with_no_search() {
    for (keys, end) in [("$", "escape"), ("$ / z", "escape"), ("$ / a", "escape")] {
        let mut view = view_of("abc\n");
        press(&mut view, keys);
        view.take(by_an_agent_as(1, (2, 3), ""));
        view.take(by_an_agent_as(2, (2, 2), "xy"));
        press(&mut view, end);
        assert_eq!(view.blocks()[0].text, "abxy\n");
        assert_eq!(anchor_and_head(&view), (1, 1), "{keys}");
    }
}

#[test]
fn a_search_goes_on_in_a_document_that_is_read_again() {
    let mut view = view_of_blocks(vec![block(1, "x\nab\n"), block(2, "ab\n")]);
    press(&mut view, "j / a");
    view.take(list_changed(1, &[2], vec![]));
    assert_eq!(view.frame().prompt.as_deref(), Some("a"));
    press(&mut view, "b enter");
    assert_eq!(view.status(), "1 of 1");
}

/// It needs no core, as the text is here.
#[test]
fn a_search_goes_on_when_the_connection_is_lost() {
    let mut desk = Desk::on_text(THREE);
    desk.press("w / a");
    desk.lose_the_connection();
    press(&mut desk.view, "b");
    assert_eq!(head(&desk.view), 6);
    desk.connect_again();
    assert_eq!(desk.view.frame().prompt.as_deref(), Some("ab"));
    desk.press("escape");
    assert_eq!(head(&desk.view), 3);
}

#[test]
fn a_search_pressed_behind_an_edit_is_begun_once_the_edit_is_made() {
    let mut desk = Desk::on_text(THREE);
    desk.press_with_the_reply_held("x / a b");
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "b cd\nab AB\nab\n");
    assert_eq!((head(&desk.view), count_of_marks(&desk.view)), (5, 3));
}

// --- What it costs ---

/// The text of the block is not the one that was laid out, though the block says that it is: what is found is
/// still that of the text that was searched. So a block that has not changed is not searched again.
#[test]
fn a_block_that_has_not_changed_is_not_searched_again() {
    let (searched, never_searched) = ([block(1, "ab ab\n")], [block(1, "cd cd\n")]);
    let sought = Sought::of("ab");
    let layout = DocumentLayout::after(
        DocumentLayout::default(),
        &searched,
        Arrival::FromElsewhere,
        &NoColors,
    )
    .looking_for(sought.clone(), &searched);

    let after = DocumentLayout::after(layout, &never_searched, Arrival::FromElsewhere, &NoColors)
        .looking_for(sought, &never_searched);

    let rows = after.rows(&never_searched, 0, 2, &[], None);
    assert!(matches!(&rows[1], Row::Line { found, .. } if *found == [0..2, 3..5]));
}
