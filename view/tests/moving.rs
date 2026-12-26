//! Moving: where each line and character target goes, how far a head may go, what a selection
//! covers, and how the window follows. Unless a test says otherwise the view shows version A of
//! `fixed_clock.rs`: line 36 is bytes 1020 to 1038, its `self` starts at 1028 and its last
//! character is at 1036; line 37 starts at 1038 and line 38, the last, at 1044.

mod support;

use std::ops::Range;

use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock, WireDocument};
use sorcerer_ide_view::actions::action::{Action, Target};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::frame::{CursorShape, Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::lookup::active_layers;
use sorcerer_ide_view::keys::mapping::{Covers, Moves, Rests};
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::keys::settings_in_force::{InForce, settings_in_force};
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::selection::{Covered, Selection};
use sorcerer_ide_view::selections::targets::position_of;
use sorcerer_ide_view::selections::text::{DocumentText, LineStarts};
use sorcerer_ide_view::view::View;
use support::{VERSION_A, press, view_with_mapping};

const ON_A_CHARACTER: &str = r#"rests = "on_a_character""#;
const ANYWHERE: &str = r#"rests = "anywhere""#;
const WITH_ITS_ENDS: &str = "selection = \"with_its_ends\"\nrests = \"on_a_character\"";
const WHOLE_LINES: &str = "selection = \"whole_lines\"\nrests = \"on_a_character\"";

/// Every action of these tests that is about the selections.
const EVERY_ACTION: [&str; 14] = [
    "move left",
    "move right",
    "move up",
    "move down",
    "move line_start",
    "move first_non_blank",
    "move line_end",
    "move first_line",
    "move line",
    "move half_window_down",
    "move half_window_up",
    "extend right",
    "collapse start",
    "collapse head",
];

#[test]
fn the_targets_of_a_line_and_of_the_document() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    run(&mut view, "move line");
    assert_eq!(head(&view), 1044);
    run(&mut view, "move first_line");
    assert_eq!(head(&view), 0);

    for (target, byte) in [
        ("line_end", 1036),
        ("line_start", 1020),
        ("first_non_blank", 1028),
    ] {
        put_the_head_at(&mut view, 1028);
        run(&mut view, &format!("move {target}"));
        assert_eq!(head(&view), byte, "{target}");
    }

    let mut anywhere = view_of_a(ANYWHERE, 20);
    put_the_head_at(&mut anywhere, 1028);
    run(&mut anywhere, "move line_end");
    assert_eq!(head(&anywhere), 1037);
}

#[test]
fn the_first_non_blank_of_a_line_of_blanks_is_its_end() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "    \nx\n")]);

    run(&mut view, "move first_non_blank");

    assert_eq!(head(&view), 3);
}

#[test]
fn left_and_right_stay_on_their_line() {
    for (settings, after_right) in [(ON_A_CHARACTER, 1036), (ANYWHERE, 1037)] {
        let mut view = view_of_a(settings, 20);
        put_the_head_at(&mut view, 1020);
        run(&mut view, "move left");
        assert_eq!(head(&view), 1020);

        put_the_head_at(&mut view, 1036);
        run(&mut view, "move right");
        run(&mut view, "move right");
        assert_eq!(head(&view), after_right, "{settings}");
    }
}

#[test]
fn up_and_down_stop_at_the_first_and_the_last_line() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    put_the_head_at(&mut view, 13);
    run(&mut view, "move up");
    assert_eq!(head(&view), 13);

    run(&mut view, "move line");
    run(&mut view, "move down");
    assert_eq!(head(&view), 1044);
}

/// As in `nvim --clean`: `5 j` with two lines left goes to the last, and `5 j` on it nowhere.
#[test]
fn more_times_than_are_left_goes_to_the_last_of_them() {
    let source = "abc\nabc\nabc\n";
    let line_starts = LineStarts::of(source);
    let text = DocumentText::of([(1, source, &line_starts)].into_iter());
    let byte_from = |byte, target| {
        let from = Selection::empty_at(Position { block: 1, byte });
        position_of(&target, &from, 5, &text, 10).map(|reached| reached.byte)
    };

    assert_eq!(byte_from(1, Target::Down), Some(9));
    assert_eq!(byte_from(9, Target::Down), None);
    assert_eq!(byte_from(5, Target::Up), Some(1));
    assert_eq!(byte_from(1, Target::Up), None);
    assert_eq!(byte_from(5, Target::Left), Some(4));
    assert_eq!(byte_from(5, Target::Right), Some(7));
}

#[test]
fn up_and_down_come_back_to_the_wanted_column() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    put_the_head_at(&mut view, 1036);
    run(&mut view, "move down");
    assert_eq!(head(&view), 1042);
    run(&mut view, "move up");
    assert_eq!(head(&view), 1036);

    run(&mut view, "move line_end");
    run(&mut view, "move up");
    assert_eq!(head(&view), 1018);
    run(&mut view, "move down");
    assert_eq!(head(&view), 1036);
    run(&mut view, "move down");
    assert_eq!(head(&view), 1042);
}

/// As in `nvim --clean`: `j h j` over an empty line comes back to the column, and `j 0 j` does not.
#[test]
fn a_step_that_goes_nowhere_keeps_the_wanted_column_and_a_move_sets_it_anew() {
    let after = |actions: &[&str]| {
        let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "abcdef\n\nabcdef\n")]);
        for action in ["move right", "move right", "move right"] {
            run(&mut view, action);
        }
        for action in actions {
            run(&mut view, action);
        }
        head(&view)
    };

    assert_eq!(after(&["move down", "move left", "move down"]), 11);
    assert_eq!(after(&["move down", "move right", "move down"]), 11);
    assert_eq!(after(&["move down", "move line_start", "move down"]), 8);
    assert_eq!(after(&["move down", "collapse head", "move down"]), 8);
}

/// As in `nvim --clean`: `$ l j` goes to the end of a longer line, and `$ h j` does not.
#[test]
fn the_end_of_the_line_is_wanted_until_the_head_moves_along_it() {
    let after = |step: &str| {
        let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "abc\nabcdef\n")]);
        for action in ["move line_end", step, "move down"] {
            run(&mut view, action);
        }
        head(&view)
    };

    assert_eq!(after("move right"), 9);
    assert_eq!(after("move left"), 5);
}

#[test]
fn the_wanted_column_is_the_drawn_column() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "\tab\n        x\n")]);
    run(&mut view, "move right");
    assert_eq!(head(&view), 1);

    run(&mut view, "move down");

    assert_eq!(head(&view), 4 + 4);
}

#[test]
fn first_line_and_line_keep_the_wanted_column() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    put_the_head_at(&mut view, 13);

    run(&mut view, "move line");
    assert_eq!(head(&view), 1044);
    run(&mut view, "move first_line");
    assert_eq!(head(&view), 13);
}

#[test]
fn half_a_window_moves_the_cursor_and_the_rows() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    let mut lines_after = |action: &str| {
        run(&mut view, action);
        (line_of_the_head(&view), first_and_last_line(&view.frame()))
    };

    // Row 0 is the header, so ten rows further down the first row shown is line 10.
    assert_eq!(lines_after("move half_window_down"), (11, (10, 29)));
    assert_eq!(lines_after("move half_window_down"), (21, (19, 38)));
    assert_eq!(lines_after("move half_window_down"), (31, (19, 38)));
    assert_eq!(lines_after("move half_window_up"), (21, (9, 28)));
    assert_eq!(lines_after("move half_window_up"), (11, (1, 19)));
    assert_eq!(lines_after("move half_window_up"), (1, (1, 19)));
}

#[test]
fn half_a_window_counts_the_header_rows_it_crosses() {
    let blocks = vec![block(1, "a\nb\n"), block(2, "c\nd\n")];
    let mut view = view_of_blocks(ON_A_CHARACTER, blocks);
    view.take(Input::Resize { rows: 4 });

    // Two rows down from `a`, on row 1, is the header on row 3: the line below it is `c`.
    run(&mut view, "move half_window_down");
    assert_eq!(head_position(&view), Position { block: 2, byte: 0 });
    run(&mut view, "move half_window_up");
    assert_eq!(head_position(&view), Position { block: 1, byte: 2 });
}

#[test]
fn a_move_scrolls_just_enough_to_show_the_head() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);

    run(&mut view, "move line");
    assert_eq!(first_and_last_line(&view.frame()), (19, 38));
    assert_eq!(view.frame().cursor.unwrap().row, 19);
    run(&mut view, "move first_line");
    assert!(matches!(view.frame().rows[0], Row::Header { .. }));

    put_the_head_at(&mut view, 13);
    view.take(Input::Scroll { rows: 10 });
    assert_eq!(view.frame().cursor, None);
    run(&mut view, "move down");
    assert_eq!(view.frame().cursor.unwrap().row, 0);
}

#[test]
fn a_window_of_one_row_shows_the_head_and_not_the_header() {
    let mut view = view_of_a(ON_A_CHARACTER, 1);

    run(&mut view, "move first_line");

    assert_eq!(first_and_last_line(&view.frame()), (1, 1));
}

#[test]
fn extend_keeps_the_anchor_and_collapse_empties() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    let extended_twice = |view: &mut View| {
        put_the_head_at(view, 1028);
        run(view, "extend right");
        run(view, "extend right");
        assert_eq!(anchor_and_head(view), (1028, 1030));
    };

    for (end, byte) in [("start", 1028), ("head", 1030), ("end", 1030)] {
        extended_twice(&mut view);
        run(&mut view, &format!("collapse {end}"));
        assert_eq!(anchor_and_head(&view), (byte, byte), "{end}");
    }
}

#[test]
fn a_move_empties_a_selection() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);
    put_the_head_at(&mut view, 1028);
    run(&mut view, "extend right");

    run(&mut view, "move right");

    assert_eq!(anchor_and_head(&view), (1030, 1030));
}

#[test]
fn with_keeps_the_anchor_a_move_extends() {
    let mut view = view_of_a(r#"move = "keeps_the_anchor""#, 20);

    run(&mut view, "move right");

    assert_eq!(anchor_and_head(&view), (0, 1));
}

#[test]
fn a_selection_between_its_ends_may_reach_the_line_end() {
    let mut between = view_of_a(ON_A_CHARACTER, 20);
    put_the_head_at(&mut between, 1033);
    run(&mut between, "extend line_end");
    assert_eq!(anchor_and_head(&between), (1033, 1037));

    let mut with_its_ends = view_of_a(WITH_ITS_ENDS, 20);
    put_the_head_at(&mut with_its_ends, 1033);
    run(&mut with_its_ends, "extend line_end");
    assert_eq!(anchor_and_head(&with_its_ends), (1033, 1036));
}

#[test]
fn what_a_selection_covers() {
    let forward = ["extend right"; 3];
    let back = ["extend left"; 3];
    for (settings, from, actions, covers, whole_lines) in [
        (ON_A_CHARACTER, 1028, &forward[..], (1028, 1031), false),
        (WITH_ITS_ENDS, 1028, &forward[..], (1028, 1032), false),
        (WITH_ITS_ENDS, 1031, &back[..], (1028, 1032), false),
        (WHOLE_LINES, 1028, &forward[..], (1020, 1038), true),
        (WHOLE_LINES, 1028, &["extend up"][..], (986, 1038), true),
    ] {
        let mut view = view_of_a(settings, 20);
        put_the_head_at(&mut view, from);
        for action in actions {
            run(&mut view, action);
        }
        assert_eq!(
            view.covered(),
            [Covered {
                start: Position {
                    block: 1,
                    byte: covers.0
                },
                end: Position {
                    block: 1,
                    byte: covers.1
                },
                whole_lines,
            }],
            "{settings} from {from}"
        );
    }
}

#[test]
fn with_its_ends_an_empty_line_covers_its_line_end() {
    let mut view = view_of_a(WITH_ITS_ENDS, 20);
    put_the_head_at(&mut view, 56);

    let covered = view.covered()[0];

    assert_eq!((covered.start.byte, covered.end.byte), (56, 57));
}

#[test]
fn the_frame_says_what_is_selected() {
    // All 39 rows are shown, so line 36 is the 36th of the lines.
    let selected_on = |view: &View, line: usize| selected_columns(view)[line - 1].1.clone();

    let mut with_its_ends = view_of_a(WITH_ITS_ENDS, 39);
    put_the_head_at(&mut with_its_ends, 1028);
    for _ in 0..3 {
        run(&mut with_its_ends, "extend right");
    }
    assert_eq!(selected_on(&with_its_ends, 36), [(8, 12)]);
    assert!(selected_on(&with_its_ends, 35).is_empty());

    let mut whole_lines = view_of_a(WHOLE_LINES, 39);
    put_the_head_at(&mut whole_lines, 1028);
    assert_eq!(selected_on(&whole_lines, 36), [(0, 18)]);
    assert!(selected_on(&whole_lines, 37).is_empty());

    let mut between = view_of_a(ON_A_CHARACTER, 39);
    put_the_head_at(&mut between, 1028);
    assert!(selected_on(&between, 36).is_empty());
    run(&mut between, "extend down");
    assert_eq!(selected_on(&between, 36), [(8, 18)]);
    assert_eq!(selected_on(&between, 37), [(0, 5)]);
}

#[test]
fn a_selection_across_blocks_is_drawn_in_each() {
    let blocks = vec![block(7, "ab\ncd"), block(3, "ef\ngh\n")];
    let mut view = view_of_blocks(ANYWHERE, blocks);
    run(&mut view, "move right");
    run(&mut view, "extend down");
    run(&mut view, "extend down");

    assert_eq!(
        selected_columns(&view),
        [
            (1, vec![(1, 3)]),
            (2, vec![(0, 2)]),
            (1, vec![(0, 1)]),
            (2, vec![]),
        ]
    );
}

#[test]
fn motions_cross_blocks_and_skip_a_block_with_no_text() {
    let blocks = vec![block(1, "a\nb\n"), lost_block(2), block(3, "c\n")];
    let mut view = view_of_blocks(ON_A_CHARACTER, blocks);
    run(&mut view, "move down");
    assert_eq!(head_position(&view), Position { block: 1, byte: 2 });
    assert_eq!(view.frame().cursor.unwrap().row, 2);

    run(&mut view, "move down");
    assert_eq!(head_position(&view), Position { block: 3, byte: 0 });
    assert_eq!(view.frame().cursor.unwrap().row, 5);

    run(&mut view, "move up");
    assert_eq!(head_position(&view), Position { block: 1, byte: 2 });
}

#[test]
fn text_that_is_not_ascii() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "aé日b\n")]);

    for (byte, column) in [(1, 1), (3, 2), (6, 3)] {
        run(&mut view, "move right");
        assert_eq!(head(&view), byte);
        assert_eq!(view.frame().cursor.unwrap().column, column);
    }
    run(&mut view, "move left");
    assert_eq!(head(&view), 3);
}

#[test]
fn a_document_with_no_text_has_no_cursor() {
    for blocks in [vec![], vec![lost_block(1)]] {
        let mut view = view_of_blocks(ON_A_CHARACTER, blocks);
        for action in EVERY_ACTION {
            run(&mut view, action);
            assert!(view.status().contains(action), "{}", view.status());
        }
        assert!(view.selections().is_empty());
        assert!(view.covered().is_empty());
        assert_eq!(view.frame().cursor, None);
    }
}

#[test]
fn the_copy_changes_under_the_cursor() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, VERSION_A)]);
    run(&mut view, "move line");
    assert_eq!(head(&view), 1044);

    let two_lines: String = VERSION_A.split_inclusive('\n').take(2).collect();
    view.take(document(vec![block(1, &two_lines)]));
    assert_eq!(anchor_and_head(&view), (56, 56));
    assert_eq!(line_of_the_head(&view), 2);

    view.take(document(vec![]));
    assert!(view.selections().is_empty());

    view.take(document(vec![block(4, "a\nb\n")]));
    assert_eq!(head_position(&view), Position { block: 4, byte: 0 });
}

#[test]
fn a_copy_that_changes_inside_a_character_leaves_the_head_on_one() {
    let mut view = view_of_blocks(ANYWHERE, vec![block(1, "abc\n")]);
    run(&mut view, "move right");
    run(&mut view, "move right");

    view.take(document(vec![block(1, "a日\n")]));

    assert_eq!(head(&view), 1);
}

#[test]
fn a_window_of_no_rows() {
    let mut view = view_of_a(ON_A_CHARACTER, 0);

    run(&mut view, "move half_window_down");
    assert_eq!(head(&view), 56);
    run(&mut view, "move line");
    assert_eq!(head(&view), 1044);
    assert_eq!(view.frame().cursor, None);
}

/// A window of no rows that is scrolled a long way stops at the last row, so scrolling back up
/// from there shows the rows near the end.
#[test]
fn a_window_of_no_rows_does_not_scroll_without_limit() {
    let mut view = view_of_a(ON_A_CHARACTER, 0);

    view.take(Input::Scroll { rows: 1_000_000 });
    view.take(Input::Scroll { rows: -5 });
    view.take(Input::Resize { rows: 1 });

    // 39 rows: the last is row 38, and 5 above it is row 33, which shows line 33.
    assert_eq!(first_and_last_line(&view.frame()), (33, 33));
}

#[test]
fn a_head_whose_block_is_lost_while_another_has_text_goes_to_the_first_text() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "a\nb\n"), block(2, "c\n")]);
    run(&mut view, "move down");
    run(&mut view, "move down");
    assert_eq!(head_position(&view), Position { block: 2, byte: 0 });

    view.take(document(vec![block(1, "a\nb\n"), lost_block(2)]));

    assert_eq!(head_position(&view), Position { block: 1, byte: 0 });
    assert!(view.selections()[0].is_empty());
}

#[test]
fn an_anchor_whose_block_is_lost_while_another_has_text_goes_to_the_head() {
    let mut view = view_of_blocks(ANYWHERE, vec![block(1, "a\nb\n"), block(2, "c\n")]);
    run(&mut view, "extend down");
    run(&mut view, "extend down");
    assert_eq!(
        view.selections()[0].anchor(),
        Position { block: 1, byte: 0 }
    );

    view.take(document(vec![lost_block(1), block(2, "c\n")]));

    let head = Position { block: 2, byte: 0 };
    assert_eq!(head_position(&view), head);
    assert_eq!(view.selections()[0].anchor(), head);
}

#[test]
fn a_selection_that_is_not_empty_keeps_its_anchor_when_the_copy_is_cut_short() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, VERSION_A)]);
    put_the_head_at(&mut view, 1028);
    for _ in 0..3 {
        run(&mut view, "extend right");
    }
    assert_eq!(anchor_and_head(&view), (1028, 1031));

    // Cut after `se`, inside line 36: the head, past the new end, goes to it.
    view.take(document(vec![block(1, &VERSION_A[..1030])]));

    assert_eq!(anchor_and_head(&view), (1028, 1030));
}

#[test]
fn a_half_window_over_a_lost_block_goes_to_the_line_below_or_above_its_header() {
    let blocks = vec![block(1, "a\nb\n"), lost_block(2), block(3, "c\nd\n")];
    let mut view = view_of_blocks(ON_A_CHARACTER, blocks);
    view.take(Input::Resize { rows: 4 });

    // Two rows down from `a`, on row 1, is the lost block's header on row 3.
    run(&mut view, "move half_window_down");
    assert_eq!(head_position(&view), Position { block: 3, byte: 0 });
    run(&mut view, "move half_window_up");
    assert_eq!(head_position(&view), Position { block: 1, byte: 2 });
}

#[test]
fn a_line_that_ends_in_a_carriage_return_is_selected_with_its_line_end() {
    let mut view = view_of_blocks(ANYWHERE, vec![block(1, "ab\r\ncd\r\n")]);
    run(&mut view, "extend down");

    assert_eq!(selected_columns(&view), [(1, vec![(0, 3)]), (2, vec![])]);
}

#[test]
fn an_action_that_wants_a_character_and_has_none_cannot_run() {
    let mut view = view_of_a(ON_A_CHARACTER, 20);

    for action in ["move to_character", "extend before_character", "register"] {
        run(&mut view, action);
        assert!(view.status().contains(action), "{}", view.status());
    }
}

#[test]
fn the_latest_active_layer_that_gives_a_setting_has_it_in_force() {
    let mapping = read_mapping(
        r#"
        name = "test"
        context.pane = ["left", "right"]
        [[layer]]
        cursor = "block"
        rests = "on_a_character"
        [[layer]]
        when = "pane == left"
        cursor = "bar"
        selection = "whole_lines"
        [[layer]]
        when = "pane == right"
        move = "keeps_the_anchor"
        "#,
        &|_| None,
    )
    .unwrap();
    let context = sorcerer_ide_view::context::Context::at_the_start(&mapping);

    assert_eq!(
        settings_in_force(&active_layers(&mapping, &context)),
        InForce {
            cursor: CursorShape::Bar,
            rests: Rests::OnACharacter,
            selection: Covers::WholeLines,
            moves: Moves::Collapses,
        }
    );
    assert_eq!(
        settings_in_force(&[]),
        InForce {
            cursor: CursorShape::Bar,
            rests: Rests::Anywhere,
            selection: Covers::Between,
            moves: Moves::Collapses,
        }
    );
}

#[test]
fn the_cursor_has_the_shape_in_force() {
    for (settings, shape) in [
        (r#"cursor = "block""#, CursorShape::Block),
        ("", CursorShape::Bar),
    ] {
        let view = view_of_a(settings, 20);
        assert_eq!(view.frame().cursor.unwrap().shape, shape);
    }
}

#[test]
fn the_built_in_keys_move_the_cursor() {
    let mut view = view_with_mapping("name = \"test\"\nparent = \"vim\"\n", 20);

    for (keys, byte) in [
        ("G", 1044),
        ("k k", 1020),
        ("^", 1028),
        ("$", 1036),
        ("l", 1036),
        ("h", 1035),
        ("0", 1020),
        ("j", 1038),
        ("g g", 0),
        ("ctrl-d ctrl-u", 0),
    ] {
        press(&mut view, keys);
        assert_eq!(head(&view), byte, "{keys}");
    }
}

#[test]
fn the_built_in_modes_set_what_a_selection_covers() {
    let covered_in = |mode: &str| {
        let mut view = view_with_mapping("name = \"test\"\nparent = \"vim\"\n", 20);
        press(&mut view, "G k k ^");
        run(&mut view, &format!("set mode {mode}"));
        press(&mut view, "l l l");
        let covered = view.covered()[0];
        assert_eq!(view.frame().cursor.unwrap().shape, CursorShape::Block);
        (covered.start.byte, covered.end.byte, covered.whole_lines)
    };

    assert_eq!(covered_in("normal"), (1031, 1031, false));
    assert_eq!(covered_in("visual"), (1028, 1032, false));
    assert_eq!(covered_in("visual_line"), (1020, 1038, true));
}

/// A view of version A with `rows` rows of text, whose one layer gives `settings`.
fn view_of_a(settings: &str, rows: usize) -> View {
    view_with_mapping(&mapping_text(settings), rows)
}

/// A view of `blocks` with 20 rows of text, whose one layer gives `settings`.
fn view_of_blocks(settings: &str, blocks: Vec<WireBlock>) -> View {
    let mapping = read_mapping(&mapping_text(settings), &|_| None).unwrap();
    let mut view = View::opening(None, Box::new(NoColours), mapping);
    view.take(document(blocks));
    view.take(Input::Resize { rows: 20 });
    view
}

fn mapping_text(settings: &str) -> String {
    format!("name = \"test\"\n[[layer]]\n{settings}\n")
}

fn document(blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Reply::Ok(Answer::Document(WireDocument {
        name: "main".to_string(),
        blocks,
    })))
}

fn block(number: u64, text: &str) -> WireBlock {
    WireBlock {
        number,
        file: "src/a.rs".to_string(),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, text.lines().count()),
        text: text.to_string(),
        version: "0".repeat(32),
        unsaved: false,
    }
}

fn lost_block(number: u64) -> WireBlock {
    WireBlock {
        state: "lost".to_string(),
        ..block(number, "one\n")
    }
}

/// Puts an empty selection at `byte` of version A, by moves from its first line.
fn put_the_head_at(view: &mut View, byte: usize) {
    let before = &VERSION_A[..byte];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    let downs = before.matches('\n').count();
    let rights = VERSION_A[line_start..byte].chars().count();
    for action in ["collapse head", "move first_line", "move line_start"] {
        run(view, action);
    }
    for _ in 0..downs {
        run(view, "move down");
    }
    for _ in 0..rights {
        run(view, "move right");
    }
    assert_eq!(anchor_and_head(view), (byte, byte));
}

fn run(view: &mut View, action: &str) {
    view.run(Action::of_text(action).unwrap());
}

/// What is selected on each line shown: the line's number, and each range of columns as its start
/// and its end.
fn selected_columns(view: &View) -> Vec<(usize, Vec<(usize, usize)>)> {
    let pairs = |ranges: Vec<Range<usize>>| {
        ranges
            .into_iter()
            .map(|range| (range.start, range.end))
            .collect()
    };
    view.frame()
        .rows
        .into_iter()
        .filter_map(|row| match row {
            Row::Line { line, selected, .. } => Some((line, pairs(selected))),
            Row::Header { .. } => None,
        })
        .collect()
}

fn head_position(view: &View) -> Position {
    view.selections()[0].head()
}

fn head(view: &View) -> usize {
    head_position(view).byte
}

fn anchor_and_head(view: &View) -> (usize, usize) {
    (view.selections()[0].anchor().byte, head(view))
}

/// The number of the head's line, from 1, in a document of one block.
fn line_of_the_head(view: &View) -> usize {
    let Position { byte, .. } = head_position(view);
    view.blocks()[0].text[..byte].matches('\n').count() + 1
}

/// The numbers of the first and the last line among the rows shown.
fn first_and_last_line(frame: &Frame) -> (usize, usize) {
    let numbers: Vec<usize> = frame
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Line { line, .. } => Some(*line),
            Row::Header { .. } => None,
        })
        .collect();
    (numbers[0], numbers[numbers.len() - 1])
}
