//! The window: one element that paints the view's frame. Each test settles a view on a core served
//! in memory, its disk holding version A of `fixed_clock.rs`, and then makes the window over it.
#![cfg(target_os = "macos")]

mod support;

use gpui::{
    ClipboardItem, Entity, Hsla, InputEvent, KeyDownEvent, MouseButton, MouseDownEvent, Pixels,
    Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, WindowAppearance, point,
    px, size,
};
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::color::colors::{Color, Span};
use sorcerer_ide_view::effect::ColorsOwed;
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_view::input::{Colored, Input};
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, WireBlock, WireBrought, WireDocument,
};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_view::to_review::Margin;
use sorcerer_ide_window::built_in_themes::flatwhite;
use sorcerer_ide_window::coloring::color_on_a_thread;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::{Painted, PaintedMark, PaintedSpan, PaintedTint};
use sorcerer_ide_window::painted_rows::PaintedRun;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use sorcerer_ide_window::start::view_with_the_mapping;
use sorcerer_ide_window::theme::Palette;
use std::sync::Arc;
use std::time::Duration;
use support::{
    A_PATH, TestCore, VERSION_A, character_width, click, cursor_painted, is_near, key_down,
    last_key, last_painted, next_answer, on_row, press_as_reported, row_painted, text_of,
    text_of_the_last_row, window_colored_by, window_of_20_rows, window_over,
};

/// A long file: 111,268 bytes that begin with lines of comment.
const CASES: &str = include_str!("../../view/tests/neovim/cases.toml");

const CASES_PATH: &str = "view/tests/neovim/cases.toml";

#[gpui::test]
fn a_drawn_window_shows_the_header_then_line_1_in_the_rows_that_fit(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);

    let painted = last_painted(&window, cx);

    assert!(matches!(painted.frame.rows[0], Row::Header { .. }));
    assert!(matches!(painted.frame.rows[1], Row::Line { line: 1, .. }));
    let height = cx.update(|window, _| window.viewport_size().height);
    let rows_that_fit = (height / LINE_HEIGHT).floor() as usize - 1;
    assert_eq!(rows_asked(&window, cx), rows_that_fit);
}

#[gpui::test]
fn a_scroll_of_three_lines_down_shows_line_4_first(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    scroll(cx, ScrollDelta::Lines(point(0., -3.)));

    assert_eq!(first_line_shown(&window, cx), Some(4));
}

#[gpui::test]
fn a_scroll_in_pixels_keeps_the_part_of_a_row_left_over(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    scroll(cx, pixels_down(LINE_HEIGHT * 2.5));
    assert_eq!(first_line_shown(&window, cx), Some(3));

    scroll(cx, pixels_down(LINE_HEIGHT * 0.5));
    assert_eq!(first_line_shown(&window, cx), Some(4));
}

#[gpui::test]
fn the_title_names_the_repository(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = window_over(core.settled_view(A_PATH), cx);

    assert_eq!(
        cx.window_title().as_deref(),
        Some("sorcerer-ide — Sorcerer IDE")
    );
}

#[gpui::test]
fn a_window_of_no_height_paints_no_rows_and_grows_again(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);

    cx.simulate_resize(size(px(800.), px(0.)));
    cx.run_until_parked();
    assert!(last_painted(&window, cx).rows.is_empty());

    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));
    cx.run_until_parked();
    let painted = last_painted(&window, cx);
    assert_eq!(painted.frame.rows.len(), 19);
    assert_eq!(painted.rows.len(), 20);
}

#[gpui::test]
fn the_system_dark_paints_the_dark_palette_and_light_the_light(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    let theme = flatwhite::theme();

    for (appearance, palette) in [
        (WindowAppearance::Dark, theme.dark),
        (WindowAppearance::Light, theme.light),
    ] {
        window.update(cx, |window, cx| window.appearance_changed(appearance, cx));
        cx.run_until_parked();

        let painted = last_painted(&window, cx);
        assert_eq!(painted.background, palette.background);
        assert_eq!(
            color_of_the_first_keyword(&painted),
            palette.style(Color::Keyword).letters
        );
    }
}

#[gpui::test]
fn a_header_is_a_band_across_the_window_and_stronger_with_the_cursor(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut settled = core.settled_view(A_PATH);
    settled.view.take(two_blocks());
    let (window, cx) = window_of_20_rows(settled, cx);

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    assert_eq!(
        painted.bands,
        [
            band(0, palette.header_band_here),
            band(3, palette.header_band),
        ]
    );
    assert!(
        painted.rows[2].is_empty(),
        "the gap has no band and no text"
    );
    assert!(painted.tints.iter().all(|tint| tint.span.row != 0));

    cx.simulate_keystrokes("j");

    assert_eq!(
        last_painted(&window, cx).bands,
        [
            band(0, palette.header_band),
            band(3, palette.header_band_here),
        ]
    );
}

/// The band on `row` of a window 800 pixels wide.
fn band(row: usize, color: Hsla) -> PaintedTint {
    PaintedTint {
        color,
        span: PaintedSpan {
            row,
            from_x: px(0.),
            to_x: px(800.),
        },
    }
}

/// Its color is the one that is easy to read on both bands, which that of the status row is not.
#[gpui::test]
fn who_brought_a_block_and_why_is_painted_behind_its_header(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut settled = core.settled_view(A_PATH);
    settled.view.take(brought_by_task_1("reads the time"));
    let (window, cx) = window_of_20_rows(settled, cx);

    let painted = last_painted(&window, cx);

    let header = &painted.rows[0];
    let said = format!("{A_PATH}  lines 1-1  task 1: reads the time");
    assert_eq!(text_of(header), said);
    let color = palette_of(&painted).header;
    assert!(header.iter().all(|run| run.color == color));
}

#[gpui::test]
fn a_long_why_is_cut_at_the_edge_of_the_text(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut settled = core.settled_view(A_PATH);
    settled.view.take(brought_by_task_1(&"why ".repeat(100)));
    let (window, cx) = window_of_20_rows(settled, cx);

    let header = row_painted(0, &window, cx);

    let columns = window.read_with(cx, |window, _| window.columns_asked());
    assert_eq!(header.chars().count(), columns);
    assert!(header.ends_with('…'), "{header}");
}

/// The two blocks of [`two_blocks`], the first brought by the agent of task 1 for the reason `why`.
fn brought_by_task_1(why: &str) -> Input {
    let Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(mut document)))) = two_blocks()
    else {
        panic!("it is a document");
    };
    document.blocks[0].brought = Some(Box::new(WireBrought {
        by: "task 1  show the clock".to_string(),
        task: Some(1),
        why: why.to_string(),
    }));
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(document))))
}

/// A document of two blocks of one line each, `a` and `b`, as the core would give it.
fn two_blocks() -> Input {
    let block = |number, text: &str| WireBlock {
        number,
        file: A_PATH.to_string(),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, 1),
        text: text.to_string(),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    };
    let document = WireDocument {
        name: "main".to_string(),
        // None that the window was not told of: the block of before would stay, as one that somebody took out.
        list: 0,
        blocks: vec![block(101, "a\n"), block(102, "b\n")],
    };
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(document))))
}

/// Line 16 is on row 16, as the header is on row 0.
#[gpui::test]
fn the_lines_to_review_are_marked_in_the_margin_and_no_text_moves(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = |marked: bool| {
        let mut settled = core.settled_view(A_PATH);
        if marked {
            let said = Push::ToReview {
                file: A_PATH.to_string(),
                change: 0,
                lines: vec![(16, 17)],
                taken_out: vec![8],
            };
            settled.view.take(Input::FromCore(Message::Push(said)));
        }
        settled
    };

    let (window, cx) = window_of_20_rows(settled(false), cx);
    let before = last_painted(&window, cx);
    let (window, cx) = window_of_20_rows(settled(true), cx);
    let painted = last_painted(&window, cx);

    let mark = |row, margin| PaintedMark { row, margin };
    assert_eq!(before.margin, []);
    assert_eq!(
        painted.margin,
        [
            mark(8, Margin::TakenOutAbove),
            mark(16, Margin::ToReview),
            mark(17, Margin::ToReview),
        ]
    );
    assert_eq!(painted.rows[..19], before.rows[..19]);
    assert_eq!(painted.cursor, before.cursor);
}

/// Line 29 of version A is `    pub fn at(time: SystemTime) -> Self {`: `at` is characters 11 and 12.
#[gpui::test]
fn the_color_behind_a_definition_is_painted_as_wide_as_its_name(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    scroll(cx, ScrollDelta::Lines(point(0., -15.)));

    let painted = last_painted(&window, cx);

    let is_the_line =
        |row: &Vec<PaintedRun>| text_of(row) == "    pub fn at(time: SystemTime) -> Self {";
    let row = painted.rows.iter().position(is_the_line).unwrap();
    let on_the_row = painted.tints.iter().filter(|tint| tint.span.row == row);
    let [tint] = on_the_row.collect::<Vec<_>>()[..] else {
        panic!("one color behind the code of the row: {:?}", painted.tints);
    };
    let definition = palette_of(&painted).style(Color::Definition);
    assert_eq!(Some(tint.color), definition.behind);
    assert!(is_near(tint.span.from_x, width * 11.));
    assert!(is_near(tint.span.to_x, width * 13.));
}

/// The test brings the thread's answer to the window itself, so that it decides when that comes.
#[gpui::test]
fn a_long_file_is_colored_after_it_is_shown(cx: &mut TestAppContext) {
    let core = TestCore::holding_at(CASES_PATH, CASES);
    let (asks, answers) = color_on_a_thread(Box::new(GrammarColors::new()));
    let (brings, for_the_window) = async_channel::unbounded();
    let settled = core.settled_view(CASES_PATH);
    let (window, cx) = window_colored_by((asks, for_the_window), settled, cx);
    let first_line = CASES.lines().next().unwrap();
    assert_eq!(row_painted(1, &window, cx), first_line);
    assert!(colored_runs(&window, cx).is_empty());

    brings.try_send(next_answer(&answers)).unwrap();
    cx.run_until_parked();

    assert_eq!(colored_runs(&window, cx)[0], first_line);
}

/// Nobody answers here, and the key is painted all the same. The answer for the text before it comes late,
/// and is dropped.
#[gpui::test]
fn a_key_in_a_long_file_waits_for_no_colors(cx: &mut TestAppContext) {
    let core = TestCore::holding_at(CASES_PATH, CASES);
    let (asks, asked) = async_channel::unbounded();
    let (brings, for_the_window) = async_channel::unbounded();
    let settled = core.settled_view(CASES_PATH);
    let (window, cx) = window_colored_by((asks, for_the_window), settled, cx);
    let before = asked.try_recv().unwrap();

    cx.simulate_keystrokes("i x");
    let first_line = format!("x{}", CASES.lines().next().unwrap());
    assert_eq!(row_painted(1, &window, cx), first_line);
    let after = asked.try_recv().unwrap();
    assert_eq!(after.text, format!("x{CASES}"));

    for (owed, painted) in [(before, vec![]), (after, vec!["x"])] {
        brings.try_send(first_letter_colored(owed)).unwrap();
        cx.run_until_parked();
        assert_eq!(colored_runs(&window, cx), painted);
    }
    assert!(asked.is_empty());
}

/// GPUI refuses a change while another is being made. Colors that come then are taken after it.
#[gpui::test]
fn colors_that_come_during_a_change_are_not_lost(cx: &mut TestAppContext) {
    let core = TestCore::holding_at(CASES_PATH, CASES);
    let (asks, asked) = async_channel::unbounded();
    let (brings, for_the_window) = async_channel::unbounded();
    let settled = core.settled_view(CASES_PATH);
    let (window, cx) = window_colored_by((asks, for_the_window), settled, cx);
    let answer = first_letter_colored(asked.try_recv().unwrap());
    let executor = cx.executor();

    brings.try_send(answer).unwrap();
    cx.update(|_, _| executor.run_until_parked());
    assert!(colored_runs(&window, cx).is_empty());
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();

    assert_eq!(colored_runs(&window, cx), ["#"]);
}

/// The person goes to another program, and comes back.
#[gpui::test]
fn a_window_that_becomes_active_has_the_core_look(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_over(settled, cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let looks_at_first = link.looks();

    cx.deactivate_window();
    assert_eq!(link.looks(), looks_at_first, "nobody looks at it");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();

    assert_eq!(link.looks(), looks_at_first + 1);
}

#[gpui::test]
fn a_refusal_is_painted_in_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let refusal = core.refusal_of_the_file("src/nothing.rs");
    let settled = core.settled_view("src/nothing.rs");
    assert_eq!(settled.view.status(), refusal);
    let (window, cx) = window_over(settled, cx);

    let painted = last_painted(&window, cx);

    assert_eq!(text_of_the_last_row(&painted), refusal);
}

#[gpui::test]
fn a_key_reaches_the_view_and_the_cursor_is_painted_a_row_down(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    assert_eq!(last_painted(&window, cx).cursor.as_ref().unwrap().row, 1);

    cx.simulate_keystrokes("j");

    let cursor = last_painted(&window, cx).cursor.unwrap();
    assert_eq!(cursor.row, 2);
    assert_eq!(cursor.shape, CursorShape::Block);
    assert_eq!(cursor.x, px(0.));
    assert!(cursor.width > px(0.), "an empty line has a cursor to see");
}

#[gpui::test]
fn a_shifted_key_reaches_the_view_as_the_character_it_types(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    assert_eq!(last_key(&window, cx), None);

    cx.simulate_keystrokes("shift-g->G");

    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(
        last_key(&window, cx),
        Some(KeyPress {
            name: "g".to_string(),
            modifiers: shift,
            typed: Some('G'),
        })
    );
}

#[gpui::test]
fn a_key_types_no_control_character_and_nothing_with_control_or_command(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);

    for (keystroke, spelling, typed) in [
        ("enter->\n", "enter", None),
        ("tab->\t", "tab", None),
        ("escape", "escape", None),
        ("space-> ", "space", Some(' ')),
        ("ctrl-space-> ", "ctrl-space", None),
        ("cmd-d->d", "cmd-d", None),
        ("alt-f->ƒ", "alt-f", Some('ƒ')),
    ] {
        press_as_reported(cx, keystroke);

        let press = last_key(&window, cx).unwrap();
        assert_eq!(press.key().to_string(), spelling);
        assert_eq!(press.typed, typed, "{spelling}");
    }
}

#[gpui::test]
fn the_cursor_is_as_wide_as_the_character_under_it_on_any_column(cx: &mut TestAppContext) {
    let core = TestCore::holding("a🙂b\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("l");
    let on_the_wide_one = cursor_painted(&window, cx);
    assert!(is_near(on_the_wide_one.x, width));
    assert!(is_near(on_the_wide_one.width, width * 2.));

    cx.simulate_keystrokes("l");
    let after_it = cursor_painted(&window, cx);
    assert!(is_near(after_it.x, width * 3.));
    assert!(is_near(after_it.width, width));
}

#[gpui::test]
fn a_click_places_the_cursor(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    click(cx, on_row(5, width * 3.5));

    let cursor = cursor_painted(&window, cx);
    assert_eq!(cursor.row, 5);
    assert!(is_near(cursor.x, width * 3.));
}

#[gpui::test]
fn a_click_on_a_wide_character_lands_on_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("日本語\na🙂b\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    click(cx, on_row(1, width * 1.5));
    assert!(is_near(cursor_painted(&window, cx).x, width));

    // Nearer to where the `b` starts than to where the wide character does.
    click(cx, on_row(2, width * 2.8));
    let cursor = cursor_painted(&window, cx);
    assert_eq!(cursor.row, 2);
    assert!(is_near(cursor.x, width));
}

#[gpui::test]
fn a_click_past_the_end_of_a_line_lands_on_its_last_character(cx: &mut TestAppContext) {
    let core = TestCore::holding("日本語\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    click(cx, on_row(1, width * 40.));

    assert!(is_near(cursor_painted(&window, cx).x, width * 2.));
}

#[gpui::test]
fn a_click_below_a_short_document_lands_on_its_last_line(cx: &mut TestAppContext) {
    let core = TestCore::holding("ab\ncd\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    click(cx, on_row(12, px(1.)));

    assert_eq!(cursor_painted(&window, cx).row, 2);
}

#[gpui::test]
fn a_drag_selects(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    press_the_button(cx, on_row(5, width * 3.5));
    move_with_the_button_held(cx, on_row(5, width * 9.5));

    let selected = last_painted(&window, cx).selected;
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].row, 5);
    assert!(is_near(selected[0].from_x, width * 3.));
    assert!(is_near(selected[0].to_x, width * 10.));
}

/// A turn of 9 rows puts line 14 on row 5 and line 16 on row 7.
#[gpui::test]
fn after_the_wheel_a_click_and_a_drag_go_by_the_rows_painted(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);
    scroll(cx, pixels_down(LINE_HEIGHT * 9.));
    let after = last_painted(&window, cx);
    assert_eq!(after.rows[5], before.rows[14]);

    press_the_button(cx, on_row(5, px(1.)));
    let clicked = last_painted(&window, cx);
    assert_eq!(clicked.cursor.map(|cursor| cursor.row), Some(5));
    assert_eq!(clicked.rows, after.rows);

    move_with_the_button_held(cx, on_row(7, px(1.)));
    let dragged = last_painted(&window, cx);
    let selected: Vec<usize> = dragged.selected.iter().map(|span| span.row).collect();
    assert_eq!(selected, [5, 6, 7]);
    assert_eq!(dragged.rows, after.rows);
}

/// Two events can come before the window paints again. The click then goes to the text the window
/// is about to show on that row.
#[gpui::test]
fn a_click_before_the_wheel_is_painted_goes_by_what_the_view_now_shows(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.update(|window, cx| {
        let wheel = turn(pixels_down(LINE_HEIGHT * 9.));
        let click = button_down(on_row(5, width * 60.5));
        window.dispatch_event(wheel.to_platform_input(), cx);
        window.dispatch_event(click.to_platform_input(), cx);
    });

    // Row 5 now shows line 14, of 66 characters. Before the turn it showed line 5, of 41.
    let cursor = cursor_painted(&window, cx);
    assert_eq!(cursor.row, 5);
    assert!(is_near(cursor.x, width * 60.), "{:?}", cursor.x);
}

#[gpui::test]
fn a_move_on_the_character_pressed_selects_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    press_the_button(cx, on_row(5, width * 3.2));
    move_with_the_button_held(cx, on_row(5, width * 3.8));

    assert_eq!(last_painted(&window, cx).selected, []);
}

#[gpui::test]
fn a_drag_out_of_the_text_goes_to_the_nearest_row_shown(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    press_the_button(cx, on_row(5, px(1.)));
    move_with_the_button_held(cx, point(px(1.), px(900.)));
    assert_eq!(cursor_painted(&window, cx).row, 18);

    move_with_the_button_held(cx, point(px(-30.), px(-30.)));
    assert_eq!(cursor_painted(&window, cx).row, 1);
}

#[gpui::test]
fn a_move_with_the_button_held_that_began_off_the_text_selects_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    click(cx, on_row(5, px(1.)));
    press_the_button(cx, on_row(19, px(1.)));
    move_with_the_button_held(cx, on_row(8, px(1.)));
    assert_eq!(cursor_painted(&window, cx).row, 5);

    // The button went down on the text once, and has been let go since.
    click(cx, on_row(6, px(1.)));
    move_with_the_button_held(cx, on_row(8, px(1.)));
    assert_eq!(cursor_painted(&window, cx).row, 6);
    assert_eq!(last_painted(&window, cx).selected, []);
}

#[gpui::test]
fn a_selected_line_end_is_painted_one_space_wide(cx: &mut TestAppContext) {
    let core = TestCore::holding("日🙂\n\nab\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("shift-v->V j");

    let selected = last_painted(&window, cx).selected;
    let rows: Vec<usize> = selected.iter().map(|span| span.row).collect();
    assert_eq!(rows, [1, 2]);
    assert!(selected.iter().all(|span| span.from_x == px(0.)));
    assert!(is_near(selected[0].to_x, width * 4.));
    assert!(is_near(selected[1].to_x, width));
}

#[gpui::test]
fn the_key_list_is_painted_above_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space ?");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.rows.len(), 20);
    assert_eq!(painted.rows[..3], before.rows[..3]);
    assert_eq!(painted.rows[19], before.rows[19]);
    let list: Vec<String> = painted.rows[3..19].iter().map(|row| text_of(row)).collect();
    assert!(list.iter().any(|row| row.contains("move down")));
    let keys = painted.frame.keys.expect("the list is open").len();
    assert_eq!(list[15], format!("… and {} more", keys - 15));
}

#[gpui::test]
fn the_key_list_goes_into_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 5.));

    cx.simulate_keystrokes("space ?");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.rows.len(), 5);
    assert!(text_of(&painted.rows[3]).ends_with(" more"));
    assert_eq!(text_of_the_last_row(&painted), "main  1 block");
}

/// The list takes rows 3 to 18, so row 2 is the last of the text.
#[gpui::test]
fn the_cursor_is_painted_above_the_open_key_list(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space ?");
    assert_eq!(cursor_painted(&window, cx).row, 1);
    press_as_reported(cx, "shift-g->G");
    assert_eq!(cursor_painted(&window, cx).row, 2);
}

#[gpui::test]
fn opening_the_key_list_keeps_a_cursor_on_the_last_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    click(cx, on_row(18, px(1.)));
    let text_under_the_cursor = last_painted(&window, cx).rows[18].clone();

    cx.simulate_keystrokes("space ?");

    assert_eq!(cursor_painted(&window, cx).row, 2);
    assert_eq!(last_painted(&window, cx).rows[2], text_under_the_cursor);
}

#[gpui::test]
fn a_click_on_the_key_list_or_the_status_row_does_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space ?");
    let before = last_painted(&window, cx);

    for row in [3, 18, 19] {
        click(cx, on_row(row, px(1.)));
        assert_eq!(last_painted(&window, cx), before, "row {row}");
    }

    click(cx, on_row(2, px(1.)));
    assert_eq!(cursor_painted(&window, cx).row, 2);
}

#[gpui::test]
fn the_menu_comes_250_ms_after_the_key(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space");
    pass(cx, 249);
    assert_eq!(keys_listed(&window, cx), None);

    pass(cx, 1);
    let menu = keys_listed(&window, cx).expect("the menu is shown");
    assert_eq!(
        menu,
        [
            "space ?",
            "space a",
            "space f",
            "space e",
            "space h",
            "space n",
            "space x",
            "space X",
            "space z",
            "space d",
            "space t",
            "space q",
            "space r",
            "space k",
            "space b",
            "space p",
            "space v",
            "space c",
            "space w",
            "space s s",
            "space s p",
            "space > >",
            "space < <"
        ]
    );
}

#[gpui::test]
fn each_key_begins_the_wait_again(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("g");
    pass(cx, 200);
    cx.simulate_keystrokes("escape g");
    pass(cx, 200);
    assert_eq!(keys_listed(&window, cx), None);

    pass(cx, 50);
    let menu = keys_listed(&window, cx).expect("the menu is shown");
    assert_eq!(menu, ["g g"]);
}

#[gpui::test]
fn the_menu_is_painted_with_the_names_of_the_keys(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space");
    pass(cx, 250);

    let painted = last_painted(&window, cx);
    let rows: Vec<String> = painted.rows.iter().map(|row| text_of(row)).collect();
    assert!(rows.iter().any(|row| row.contains("find a definition")));
    assert!(!rows.iter().any(|row| row.contains("find_definition")));
}

#[gpui::test]
fn the_prompt_is_painted_in_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes(": q");

    let painted = last_painted(&window, cx);
    assert_eq!(text_of_the_last_row(&painted), ":q");
    let cursor = painted.cursor.unwrap();
    assert_eq!((cursor.row, cursor.shape), (19, CursorShape::Bar));
    assert!(is_near(cursor.x, width * 2.));
}

/// The match that the cursor goes to has the stronger color, and a tab before a match counts as it is drawn.
#[gpui::test]
fn a_search_is_painted_after_a_slash_and_its_matches_are_marked(cx: &mut TestAppContext) {
    let core = TestCore::holding("a time\n\ttime Time\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("/ t i m e");

    let painted = last_painted(&window, cx);
    assert_eq!(text_of_the_last_row(&painted), "/time");
    let palette = palette_of(&painted);
    let found: Vec<(usize, Hsla)> = painted
        .found
        .iter()
        .map(|tint| (tint.span.row, tint.color))
        .collect();
    let others = palette.found;
    assert_eq!(found, [(1, palette.found_here), (2, others), (2, others)]);
    assert!(is_near(painted.found[1].span.from_x, width * 4.));
    assert!(is_near(painted.found[1].span.to_x, width * 8.));
}

#[gpui::test]
fn the_list_to_add_from_is_painted_above_its_prompt(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space f f i x");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.rows.len(), 20);
    assert_eq!(painted.frame.rows.len(), before.frame.rows.len() - 1);
    assert_eq!(painted.rows[..18], before.rows[..18]);
    assert_eq!(text_of(&painted.rows[18]), format!("> {A_PATH}"));
    assert_eq!(painted.rows[18][0].color, palette_of(&painted).key_name);
    assert_eq!(text_of_the_last_row(&painted), "files: fix");
    let cursor = painted.cursor.expect("a cursor to see");
    assert_eq!((cursor.row, cursor.shape), (19, CursorShape::Bar));
    assert!(is_near(cursor.x, width * 10.));
}

/// Nothing is shown yet, so no block is in the way of any row.
#[gpui::test]
fn a_row_to_choose_is_plain_and_the_chosen_one_has_the_color_of_a_key(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let nothing_shown = core.settled(view_with_the_mapping(None, None));
    let (window, cx) = window_of_20_rows(nothing_shown, cx);

    cx.simulate_keystrokes("space a");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let listed = list_painted(&painted);
    assert!(listed.len() > 1);
    assert!(text_of(&listed[0]).starts_with("> "));
    assert_eq!(listed[0][0].color, palette.key_name);
    for row in &listed[1..] {
        assert!(text_of(row).starts_with("  "));
        assert_eq!(row[0].color, palette.style(Color::Plain).letters);
    }
}

/// It is a file that Git ignores. The letters that were typed are marked in it as in any row.
#[gpui::test]
fn a_row_that_stands_back_has_the_color_of_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.disk.write("target/fixed.log", "tick\n");
    core.disk.ignore("target");
    core.read_the_repository();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("space f f i x");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let listed = list_painted(&painted);
    assert_eq!(text_of(&listed[1]), "  target/fixed.log");
    assert!(listed[1].iter().all(|run| run.color == palette.status));
    assert!(
        listed[1]
            .iter()
            .any(|run| run.behind == Some(palette.found))
    );
}

/// The whole file is shown, so every node of it is in the document.
#[gpui::test]
fn a_row_of_what_is_in_the_document_says_so_and_can_be_chosen(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes(": a d d _ t o _ d o c u m e n t enter enter");

    let painted = last_painted(&window, cx);
    assert_eq!(text_of_the_last_row(&painted), "add: fixed_clock.rs > ");
    let listed = list_painted(&painted);
    assert!(text_of(&listed[0]).starts_with("> "));
    for row in listed {
        assert!(text_of(&row).ends_with("(in the document)"));
    }
}

/// The window is 800 pixels wide. What a person types is at the end of the line, so the beginning is out of sight.
#[gpui::test]
fn a_long_instruction_is_shown_to_its_end(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("space t a");
    let painted = last_painted(&window, cx);
    let typed = text_of_the_last_row(&painted);
    assert!(typed.starts_with("task for "), "{typed}");
    let after_it = width * typed.chars().count() as f32;
    assert!(is_near(painted.cursor.unwrap().x, after_it));

    for _ in 0..200 {
        cx.simulate_keystrokes("a");
    }
    let painted = last_painted(&window, cx);
    assert!(text_of_the_last_row(&painted).ends_with(&"a".repeat(201)));
    let cursor = painted.cursor.expect("a cursor to see");
    assert_eq!((cursor.row, cursor.shape), (19, CursorShape::Bar));
    let end = cursor.x + cursor.width;
    assert!(end <= px(800.) && end > px(700.), "{end:?}");
}

/// The list has one row, row 18, above its prompt. A drag that begins on it selects nothing. The person's
/// mapping closes the list at a click, so that a click the view is given shows: one on the text does.
#[gpui::test]
fn a_click_on_the_list_does_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let own = "name = \"mine\"\nparent = \"vim\"\n\n[[layer]]\nwhen = \"list == open\"\nclick = \"prompt_cancel\"\n";
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(own.to_string())));
    let (window, cx) = window_of_20_rows(core.settled(view), cx);
    cx.simulate_keystrokes("space f");
    let before = last_painted(&window, cx);

    for row in [18, 19] {
        click(cx, on_row(row, px(1.)));
        assert_eq!(last_painted(&window, cx), before, "row {row}");
    }
    press_the_button(cx, on_row(18, px(1.)));
    move_with_the_button_held(cx, on_row(3, px(1.)));
    assert_eq!(last_painted(&window, cx), before);

    click(cx, on_row(3, px(1.)));
    assert_eq!(last_painted(&window, cx).frame.choices, None);
}

/// The view gives up to 10 rows of the list however small the window is. Those painted are the ones that fit,
/// the chosen one among them.
#[gpui::test]
fn the_list_goes_into_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let nothing_shown = core.settled(view_with_the_mapping(None, None));
    let (window, cx) = window_of_20_rows(nothing_shown, cx);
    cx.simulate_keystrokes(
        ": a d d _ t o _ d o c u m e n t enter enter ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n",
    );
    let chosen = text_of(&list_painted(&last_painted(&window, cx))[5]);
    assert!(chosen.starts_with("> "), "{chosen}");

    for height in [5, 3, 2] {
        cx.simulate_resize(size(px(800.), LINE_HEIGHT * height as f32));
        cx.run_until_parked();

        let painted = last_painted(&window, cx);
        assert_eq!(painted.rows.len(), height);
        assert_eq!(text_of_the_last_row(&painted), "add: fixed_clock.rs > ");
        let above: Vec<String> = painted.rows[..height - 1]
            .iter()
            .map(|row| text_of(row))
            .collect();
        assert_eq!(above.last(), Some(&chosen), "{height} rows");
    }
    for height in [1, 0] {
        cx.simulate_resize(size(px(800.), LINE_HEIGHT * height as f32));
        cx.run_until_parked();

        assert_eq!(last_painted(&window, cx).rows.len(), height);
    }
}

/// Seven rows of a list are of the file below, and the sixth is `now`. An agent changes that before `enter` takes it, which
/// is said in a row below the others. It is seen however few rows there are, and the chosen one beside it.
#[gpui::test]
fn what_is_said_of_a_list_stays_in_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::holding(&format!("fn first() {{}}\n{VERSION_A}fn last() {{}}\n"));
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space a ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n");
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    cx.simulate_keystrokes("enter");

    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 5.));
    cx.run_until_parked();

    let painted = last_painted(&window, cx);
    let rows: Vec<String> = painted.rows.iter().map(|row| text_of(row)).collect();
    assert!(rows[2].starts_with("> FixedClock::now  "), "{rows:?}");
    let said = "  it changed since it was listed: choose again";
    assert_eq!(rows[3..], [said, "definitions: "]);
    assert_eq!(painted.rows[3][0].color, palette_of(&painted).status);
}

/// The marked letters are on the color of a match, with the color that the others of their row have.
#[gpui::test]
fn the_letters_that_were_typed_are_marked_in_the_list(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("space a n o w");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let row = &list_painted(&painted)[0];
    let marked: Vec<&PaintedRun> = row.iter().filter(|run| run.behind.is_some()).collect();
    assert_eq!(marked.len(), 1, "{row:?}");
    assert_eq!(
        (marked[0].text.as_str(), marked[0].color),
        ("now", palette.key_name)
    );
    let mark = painted
        .tints
        .iter()
        .find(|tint| tint.color == palette.found);
    let mark = &mark.expect("the mark is painted").span;
    let before = "> FixedClock::".len() as f32;
    assert!(is_near(mark.from_x, width * before));
    assert!(is_near(mark.to_x, width * (before + 3.)));
}

/// The row with the panel's cursor has the band. What was taken out has the color of the status row.
#[gpui::test]
fn the_review_panel_is_painted_over_the_text(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space r j tab");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let panel = painted.frame.panel.as_ref().expect("the panel is open");
    let texts: Vec<String> = painted.rows.iter().map(|row| text_of(row)).collect();
    assert_eq!(texts[0], "to review: 1 change by 1 agent");
    let of_the_panel: Vec<&String> = panel.rows.iter().map(|row| &row.text).collect();
    let end = of_the_panel.len() + 1;
    assert_eq!(texts[1..end].iter().collect::<Vec<_>>(), of_the_panel);
    assert_eq!(texts.len(), end + 1, "the status row comes last");

    let color = |row: usize| painted.rows[row][0].color;
    assert_eq!((color(0), color(1)), (palette.header, palette.header));
    assert_eq!(color(2), palette.code.plain.letters);
    assert_eq!(painted.bands, [band(2, palette.header_band_here)]);
    assert_eq!((painted.cursor.as_ref(), painted.margin.len()), (None, 0));

    cx.simulate_keystrokes("q");
    assert_eq!(last_painted(&window, cx), before);
}

#[gpui::test]
fn a_line_that_an_agent_took_out_has_the_status_color_in_the_panel(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "first");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("space r j a q");
    core.change_now(Author::Session(SessionNumber::FIRST), "second");
    link.bring_the_next_change();
    cx.run_until_parked();

    cx.simulate_keystrokes("space r j tab");

    let painted = last_painted(&window, cx);
    let palette = palette_of(&painted);
    let color_of = |text: &str| {
        let is_it = |row: &&Vec<PaintedRun>| text_of(row).contains(text);
        painted.rows.iter().find(is_it).expect("a row has it")[0].color
    };
    assert_eq!(color_of("// first"), palette.status);
    assert_eq!(color_of("// second"), palette.code.plain.letters);
}

/// The panel and the list of keys share the window, and the status row stays.
#[gpui::test]
fn the_review_panel_goes_into_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("space r j tab");

    for height in [5, 3, 2, 1, 0] {
        cx.simulate_resize(size(px(800.), LINE_HEIGHT * height as f32));
        cx.run_until_parked();

        let painted = last_painted(&window, cx);
        assert_eq!(painted.rows.len(), height);
        if height >= 3 {
            assert_eq!(painted.bands.len(), 1, "the row with the cursor is seen");
        }
    }
}

#[gpui::test]
fn the_history_covers_the_text_and_goes_into_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space h");
    let open = last_painted(&window, cx);
    assert!(text_of(&open.rows[0]).starts_with("history"));
    assert_ne!(open.rows[1], before.rows[1]);

    for height in [5, 2, 1, 0, 20] {
        cx.simulate_resize(size(px(800.), LINE_HEIGHT * height as f32));
        cx.run_until_parked();
        assert!(last_painted(&window, cx).rows.len() <= height, "{height}");
    }

    cx.simulate_keystrokes("q");
    assert_eq!(last_painted(&window, cx).rows, before.rows);
}

#[gpui::test]
fn a_click_on_the_review_panel_does_nothing_to_the_text(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let before = last_painted(&window, cx);
    cx.simulate_keystrokes("space r");
    let open = last_painted(&window, cx);

    for row in [0, 2, 12, 19] {
        click(cx, on_row(row, px(20.)));
        assert_eq!(last_painted(&window, cx), open);
    }

    cx.simulate_keystrokes("q");
    assert_eq!(last_painted(&window, cx), before);
}

#[gpui::test]
fn a_copy_reaches_the_clipboard(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = window_over(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("y y");

    let line_1 = VERSION_A.split_inclusive('\n').next();
    assert_eq!(clipboard_text(cx).as_deref(), line_1);
}

#[gpui::test]
fn command_c_copies_to_the_clipboard(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("one\n"));

    cx.simulate_keystrokes("v l cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("on"));
    assert_eq!(row_painted(1, &window, cx), "one");
}

#[gpui::test]
fn command_x_takes_out_what_it_copies(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("cmd-x");

    assert_eq!(clipboard_text(cx).as_deref(), Some("one\n"));
    assert_eq!(row_painted(1, &window, cx), "two");
}

#[gpui::test]
fn command_v_puts_in_what_another_program_copied(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.write_to_clipboard(ClipboardItem::new_string("x".to_string()));

    cx.simulate_keystrokes("cmd-v i cmd-v y");

    assert_eq!(row_painted(1, &window, cx), "xxyone");
}

#[gpui::test]
fn quit_closes_the_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = window_over(core.settled_view(A_PATH), cx);
    assert_eq!(cx.windows().len(), 1);

    cx.simulate_keystrokes(": q enter");

    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test]
fn a_key_goes_on_to_the_system_only_with_command(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = window_over(core.settled_view(A_PATH), cx);

    for (keystroke, goes_on) in [
        ("j->j", false),
        ("escape", false),
        ("ctrl-d", false),
        ("alt-f->ƒ", false),
        ("cmd-q", true),
        ("cmd-shift-j", true),
    ] {
        let event = key_down(keystroke).to_platform_input();
        let result = cx.update(|window, cx| window.dispatch_event(event, cx));
        assert_eq!(result.propagate, goes_on, "{keystroke}");
    }
}

#[gpui::test]
fn a_key_held_down_repeats(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    let repeated = KeyDownEvent {
        is_held: true,
        ..key_down("j->j")
    };

    cx.simulate_event(key_down("j->j"));
    cx.simulate_event(repeated.clone());
    cx.simulate_event(repeated);

    assert_eq!(cursor_painted(&window, cx).row, 4);
}

#[gpui::test]
fn a_persons_own_mapping_is_in_force_from_the_start(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let own = "name = \"mine\"\nparent = \"vim\"\n\n[[layer]]\nkeys.\"H\" = \"move down\"\n";
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(own.to_string())));
    let (window, cx) = window_over(core.settled(view), cx);
    assert_eq!(
        text_of_the_last_row(&last_painted(&window, cx)),
        "main  1 block"
    );

    cx.simulate_keystrokes("shift-h->H j");

    assert_eq!(cursor_painted(&window, cx).row, 3);
}

#[gpui::test]
fn an_own_mapping_set_aside_is_a_notice_and_the_built_in_keys_work(cx: &mut TestAppContext) {
    let unreadable = "keys.toml cannot be read: permission denied";
    let faulty = "name = \"mine\"\nparent = \"vim\"\n\n[[layer]]\nkeys.\"H\" = \"moov down\"\n";
    for (own, notice) in [
        (Err(unreadable.to_string()), unreadable),
        (
            Ok(faulty.to_string()),
            "keys.toml, line 5: no action named moov",
        ),
    ] {
        let core = TestCore::with_version_a();
        let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(own));
        let (window, cx) = window_over(core.settled(view), cx);
        assert_eq!(text_of_the_last_row(&last_painted(&window, cx)), notice);

        cx.simulate_keystrokes("j");

        assert_eq!(cursor_painted(&window, cx).row, 2);
        assert_eq!(
            text_of_the_last_row(&last_painted(&window, cx)),
            "main  1 block"
        );
    }
}

// --- What a test does and reads --------------------------------------------------------------------

fn clipboard_text(cx: &VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// Has `milliseconds` pass, and what was timed to happen by then.
fn pass(cx: &mut VisualTestContext, milliseconds: u64) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}

/// The keys in the list that the last frame shows, or `None` where it shows none.
fn keys_listed(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<Vec<String>> {
    let keys = last_painted(window, cx).frame.keys?;
    Some(keys.into_iter().map(|line| line.keys).collect())
}

fn rows_asked(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> usize {
    window.read_with(cx, |window, _| window.rows_asked())
}

/// The number of the first line in the last painted frame, if it has one.
fn first_line_shown(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<usize> {
    last_painted(window, cx)
        .frame
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Line { line, .. } => Some(*line),
            Row::Gap | Row::Doing { .. } | Row::Header { .. } => None,
        })
}

/// Turns the wheel over the window by `delta`, as the system reports it.
fn scroll(cx: &mut VisualTestContext, delta: ScrollDelta) {
    cx.simulate_event(turn(delta));
}

/// The event of that turn.
fn turn(delta: ScrollDelta) -> ScrollEvent {
    ScrollEvent {
        position: point(px(10.), px(10.)),
        delta,
        ..ScrollEvent::default()
    }
}

/// A precise scroll of `distance` down the text: the system reports it as a negative `y`.
fn pixels_down(distance: Pixels) -> ScrollDelta {
    ScrollDelta::Pixels(point(px(0.), -distance))
}

/// The color the first `Keyword` run of the frame was painted in.
fn color_of_the_first_keyword(painted: &Painted) -> gpui::Hsla {
    let (row, run) = painted
        .frame
        .rows
        .iter()
        .enumerate()
        .find_map(|(row, shown)| match shown {
            Row::Line { runs, .. } => runs
                .iter()
                .position(|run| run.color == Color::Keyword)
                .map(|run| (row, run)),
            Row::Gap | Row::Doing { .. } | Row::Header { .. } => None,
        })
        .expect("the frame holds a keyword");
    painted.rows[row][run].color
}

/// The palette `painted` was painted in.
fn palette_of(painted: &Painted) -> Palette {
    let theme = flatwhite::theme();
    if painted.background == theme.dark.background {
        theme.dark
    } else {
        theme.light
    }
}

/// The painted rows of the list to add from, which are those just above the status row.
fn list_painted(painted: &Painted) -> Vec<Vec<PaintedRun>> {
    let choices = painted.frame.choices.as_ref().expect("the list is open");
    let above_the_status = painted.rows.len().saturating_sub(1);
    let listed = choices.rows.len().min(above_the_status);
    painted.rows[above_the_status - listed..above_the_status].to_vec()
}

/// The text of each run of the last painted frame that has a color.
fn colored_runs(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    let rows = last_painted(window, cx).frame.rows;
    let runs = rows.into_iter().flat_map(|row| match row {
        Row::Line { runs, .. } => runs,
        Row::Gap | Row::Doing { .. } | Row::Header { .. } => Vec::new(),
    });
    runs.filter(|run| run.color != Color::Plain)
        .map(|run| run.text)
        .collect()
}

/// An answer to `owed` that gives a color to the first letter alone.
fn first_letter_colored(owed: ColorsOwed) -> Colored {
    Colored {
        block: owed.block,
        version: owed.version,
        file: owed.file,
        lines: owed.lines,
        spans: vec![Span {
            bytes: 0..1,
            color: Color::Keyword,
        }],
    }
}

fn press_the_button(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_event(button_down(at));
}

/// The event of the left button going down on `position`.
fn button_down(position: Point<Pixels>) -> MouseDownEvent {
    MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    }
}

fn move_with_the_button_held(cx: &mut VisualTestContext, to: Point<Pixels>) {
    cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::default());
}
