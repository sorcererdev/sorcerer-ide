//! The pointer and the wheel: where a click and a drag put the head, what the wheel moves, and what
//! brings the head back into view. The view shows version A of `fixed_clock.rs` with the built-in
//! mapping. In 40 rows its line 36 is on row 36: bytes 1020 to 1038, the last character at 1036.

mod support;

use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::{
    VERSION_A, anchor_and_head, block, head, lost_block, press, put_the_head_at, run,
    view_of_blocks_with_mapping, view_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn a_click_puts_the_head_at_the_pointer_or_at_the_text_nearest_to_it() {
    for (row, column, byte) in [
        (36, 10, 1030),
        (0, 0, 0),
        (36, 60, 1036),
        (39, 0, 1044),
        (1000, 0, 1044),
        (2, 5, 56),
    ] {
        let mut view = view_of_version_a(40);
        click(&mut view, row, column);
        assert_eq!(anchor_and_head(&view), (byte, byte), "{row}, {column}");
        assert_eq!(view.context("mode"), Some("normal"));
    }
}

#[test]
fn a_click_counts_its_row_from_the_top_of_the_window() {
    let mut view = view_of_version_a(20);
    view.take(Input::Wheel { rows: 19 });

    click(&mut view, 17, 10);

    assert_eq!(head(&view), 1030);
    assert_eq!(first_line(&view.frame()), 20);
}

#[test]
fn a_click_on_the_header_of_a_block_goes_to_the_first_line_below_it() {
    let blocks = vec![block(1, "a\n"), lost_block(2), block(3, "b\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);

    for (row, number) in [(2, 3), (1, 1), (3, 3), (0, 1), (9, 3)] {
        click(&mut view, row, 0);
        assert_eq!(view.selections()[0].head().block, number, "row {row}");
    }
}

/// The tab fills columns 1 to 3. Each `漢` is one column to the view, however wide it is painted,
/// and three bytes long.
#[test]
fn a_click_finds_the_character_beside_a_tab_and_among_wide_ones() {
    let blocks = vec![block(1, "a\tb\n漢漢x\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);

    for (row, column, byte) in [
        (1, 0, 0),
        (1, 1, 1),
        (1, 3, 1),
        (1, 4, 2),
        (2, 0, 4),
        (2, 1, 7),
        (2, 2, 10),
    ] {
        click(&mut view, row, column);
        assert_eq!(head(&view), byte, "{row}, {column}");
    }
}

#[test]
fn a_drag_selects_from_the_click_to_the_pointer() {
    let mut view = view_of_version_a(40);
    click(&mut view, 36, 10);

    drag(&mut view, 36, 14);
    assert_eq!(covered(&view), (1030, 1035));
    assert_eq!(view.context("mode"), Some("visual"));

    drag(&mut view, 36, 8);
    assert_eq!(covered(&view), (1028, 1031));
    drag(&mut view, 35, 9);
    assert_eq!(anchor_and_head(&view), (1030, 995));
}

#[test]
fn a_click_leaves_a_visual_mode() {
    for keys in ["v l", "V j"] {
        let mut view = view_of_version_a(40);
        press(&mut view, keys);
        click(&mut view, 36, 10);
        assert_eq!(anchor_and_head(&view), (1030, 1030), "{keys}");
        assert_eq!(view.context("mode"), Some("normal"), "{keys}");
    }
}

#[test]
fn the_wheel_moves_the_window_and_not_the_head() {
    let mut view = view_of_version_a(20);

    view.take(Input::Wheel { rows: 3 });

    assert_eq!(first_line(&view.frame()), 4);
    assert_eq!(head(&view), 0);
    assert_eq!(view.frame().cursor, None);
    view.take(Input::Wheel { rows: -100 });
    assert_eq!(view.frame().cursor.unwrap().row, 1);
}

#[test]
fn with_no_text_a_click_and_a_drag_do_nothing() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);
    let before = view.frame();

    click(&mut view, 0, 3);
    drag(&mut view, 0, 5);

    assert_eq!(view.frame(), before);
    assert_eq!(view.context("mode"), Some("normal"));
}

#[test]
fn what_no_layer_binds_does_nothing() {
    let mut view = view_with_mapping(
        "name = \"test\"\n[[layer]]\nkeys.\"g g\" = \"move down\"\n",
        20,
    );
    press(&mut view, "g");
    let before = view.frame();

    click(&mut view, 5, 5);
    drag(&mut view, 6, 5);
    view.take(Input::Wheel { rows: 3 });

    assert_eq!(view.frame(), before);
    assert_eq!(view.pending_keys(), "g");
}

#[test]
fn the_wheel_leaves_what_has_begun_and_what_waits() {
    let mut view = view_of_version_a(20);
    put_the_head_at(&mut view, 1033);
    press(&mut view, "\" + y i");
    view.take(Input::Wheel { rows: -3 });
    assert_eq!(view.pending_keys(), "i");
    assert_eq!(view.context("waiting"), Some("copy"));
    press(&mut view, "w");
    assert_eq!(view.register().unwrap().text, "time");
    assert!(view.next_effect().is_some());

    let mut view = view_of_version_a(20);
    press(&mut view, "3");
    view.take(Input::Wheel { rows: 3 });
    press(&mut view, "j");
    assert_eq!(line_of_the_head(&view), 4);
}

#[test]
fn a_click_and_a_drag_drop_the_pending_keys_and_the_operator() {
    for pointed in [Input::Click(at(3, 4)), Input::Drag(at(3, 4))] {
        let mut view = view_of_version_a(40);
        press(&mut view, "y i");

        view.take(pointed.clone());

        assert_eq!(view.pending_keys(), "", "{pointed:?}");
        assert_eq!(view.context("waiting"), Some("nothing"), "{pointed:?}");
        assert_eq!(head(&view), 61, "{pointed:?}");
        assert!(view.register().is_none(), "{pointed:?}");
    }
}

/// After a click `j` goes one line down, not three, and `y y` stays off the clipboard.
#[test]
fn a_click_drops_a_count_and_a_register_in_every_mode() {
    for mode in ["escape", "v", "V"] {
        let mut view = view_of_version_a(40);
        press(&mut view, mode);
        press(&mut view, "3");
        click(&mut view, 5, 0);
        press(&mut view, "j");
        assert_eq!(line_of_the_head(&view), 6, "{mode}");

        press(&mut view, mode);
        press(&mut view, "\" +");
        click(&mut view, 5, 0);
        press(&mut view, "y y");
        assert!(view.register().is_some(), "{mode}");
        assert_eq!(view.next_effect(), None, "{mode}");
    }
}

#[test]
fn with_the_prompt_open_only_the_wheel_is_heard() {
    let mut view = view_of_version_a(20);
    press(&mut view, ": m");
    let before = view.frame();

    click(&mut view, 5, 5);
    drag(&mut view, 6, 5);
    assert_eq!(view.frame(), before);

    view.take(Input::Wheel { rows: 3 });
    assert_eq!(first_line(&view.frame()), 4);
    assert_eq!(view.frame().prompt.as_deref(), Some("m"));
}

#[test]
fn the_pointer_leaves_a_notice() {
    let mut view = view_of_version_a(20).with_notice("a fault".to_string());

    click(&mut view, 3, 0);
    view.take(Input::Wheel { rows: 1 });

    assert_eq!(view.status(), "a fault");
}

/// The place of the pointer is used by the action it was bound to and by no later one.
#[test]
fn an_action_of_the_pointer_cannot_run_by_name() {
    let mut view = view_of_version_a(40);
    click(&mut view, 36, 10);

    for action in ["place_cursor", "drag_selection", "scroll_with_wheel"] {
        run(&mut view, action);
        assert_eq!(view.status(), format!("{action} cannot run now"));
    }
}

#[test]
fn only_what_moves_a_head_or_uses_a_selection_brings_it_into_view() {
    for (keys, comes_back) in [
        ("escape", false),
        ("3", false),
        ("\" +", false),
        ("v", false),
        ("space ?", false),
        (":", false),
        (": x backspace escape", false),
        ("z", false),
        ("g", false),
        ("j", true),
        ("k", true),
        ("y", true),
        ("y y", true),
        ("v i w", true),
        ("v escape", true),
    ] {
        let mut view = view_of_version_a(20);
        view.take(Input::Wheel { rows: 10 });
        press(&mut view, keys);
        assert_eq!(view.frame().cursor.is_some(), comes_back, "{keys}");
    }
}

fn view_of_version_a(rows: usize) -> View {
    view_with_mapping(BUILT_IN, rows)
}

fn at(row: usize, column: usize) -> Pointer {
    Pointer { row, column }
}

fn click(view: &mut View, row: usize, column: usize) {
    view.take(Input::Click(at(row, column)));
}

fn drag(view: &mut View, row: usize, column: usize) {
    view.take(Input::Drag(at(row, column)));
}

/// What the first selection covers, as its first byte and the byte after its last.
fn covered(view: &View) -> (usize, usize) {
    let covered = view.covered()[0];
    (covered.start.byte, covered.end.byte)
}

/// The number of the head's line, from 1.
fn line_of_the_head(view: &View) -> usize {
    VERSION_A[..head(view)].matches('\n').count() + 1
}

/// The number of the first line among the rows shown.
fn first_line(frame: &Frame) -> usize {
    frame
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Line { line, .. } => Some(*line),
            Row::Gap | Row::Header { .. } => None,
        })
        .unwrap()
}
