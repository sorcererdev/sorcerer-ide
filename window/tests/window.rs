//! The window: one element that paints the view's frame. Each test settles a view on a core served
//! in memory, its disk holding version A of `fixed_clock.rs`, and then makes the window over it.
#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{
    Entity, InputEvent, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, Pixels, Point,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, WindowAppearance, point, px, size,
};
use sorcerer_ide_view::colour::GrammarColours;
use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::sorcerer_ide::agents::main::Agents;
use sorcerer_ide_view::sorcerer_ide::documents::main::Documents;
use sorcerer_ide_view::sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide_view::sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide_view::sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{Reply, Request};
use sorcerer_ide_view::sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::{Painted, PaintedCursor};
use sorcerer_ide_window::painted_rows::PaintedRun;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use sorcerer_ide_window::start::view_with_the_mapping;
use sorcerer_ide_window::theme::Theme;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
const VERSION_A: &str = include_str!("../../tests/fixtures/fixed_clock_a.rs.txt");

/// The path of version A from the repository's root.
const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// How long a test waits for any one reply before it fails: far longer than an answer in memory
/// takes, so it never decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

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
fn a_scroll_of_three_lines_down_shows_line_3_first(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    scroll(cx, ScrollDelta::Lines(point(0., -3.)));

    assert_eq!(first_line_shown(&window, cx), Some(3));
}

#[gpui::test]
fn a_scroll_in_pixels_keeps_the_part_of_a_row_left_over(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    scroll(cx, pixels_down(LINE_HEIGHT * 2.5));
    assert_eq!(first_line_shown(&window, cx), Some(2));

    scroll(cx, pixels_down(LINE_HEIGHT * 0.5));
    assert_eq!(first_line_shown(&window, cx), Some(3));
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
fn the_system_dark_paints_the_dark_theme_and_light_the_light(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);

    for (appearance, theme) in [
        (WindowAppearance::Dark, Theme::Dark),
        (WindowAppearance::Light, Theme::Light),
    ] {
        window.update(cx, |window, cx| window.appearance_changed(appearance, cx));
        cx.run_until_parked();

        let painted = last_painted(&window, cx);
        assert_eq!(painted.background, theme.background());
        assert_eq!(
            colour_of_the_first_keyword(&painted),
            theme.colour(Colour::Keyword)
        );
    }
    assert_ne!(
        Theme::Dark.colour(Colour::Keyword),
        Theme::Light.colour(Colour::Keyword)
    );
}

#[gpui::test]
fn a_refusal_is_painted_in_the_status_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let refusal = core.refusal_of_the_file("src/nothing.rs");
    let view = core.settled_view("src/nothing.rs");
    assert_eq!(view.status(), refusal);
    let (window, cx) = window_over(view, cx);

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

    cx.simulate_keystrokes("f1");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.rows.len(), 20);
    assert_eq!(painted.rows[..7], before.rows[..7]);
    assert_eq!(painted.rows[19], before.rows[19]);
    let list: Vec<String> = painted.rows[7..19].iter().map(|row| text_of(row)).collect();
    assert!(list.iter().any(|row| row.contains("move next_word_start")));
    let keys = painted.frame.keys.expect("the list is open").len();
    assert_eq!(list[11], format!("… and {} more", keys - 11));
}

#[gpui::test]
fn the_key_list_goes_into_a_small_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 5.));

    cx.simulate_keystrokes("f1");

    let painted = last_painted(&window, cx);
    assert_eq!(painted.rows.len(), 5);
    assert!(text_of(&painted.rows[3]).ends_with(" more"));
    assert_eq!(text_of_the_last_row(&painted), "main  1 block");
}

/// The list takes rows 7 to 18, so row 6 is the last of the text.
#[gpui::test]
fn the_cursor_is_painted_above_the_open_key_list(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("f1");
    assert_eq!(cursor_painted(&window, cx).row, 1);
    press_as_reported(cx, "shift-g->G");
    assert_eq!(cursor_painted(&window, cx).row, 6);
}

#[gpui::test]
fn opening_the_key_list_keeps_a_cursor_on_the_last_row(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    click(cx, on_row(18, px(1.)));
    let text_under_the_cursor = last_painted(&window, cx).rows[18].clone();

    cx.simulate_keystrokes("f1");

    assert_eq!(cursor_painted(&window, cx).row, 6);
    assert_eq!(last_painted(&window, cx).rows[6], text_under_the_cursor);
}

#[gpui::test]
fn a_click_on_the_key_list_or_the_status_row_does_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("f1");
    let before = last_painted(&window, cx);

    for row in [7, 18, 19] {
        click(cx, on_row(row, px(1.)));
        assert_eq!(last_painted(&window, cx), before, "row {row}");
    }

    click(cx, on_row(6, px(1.)));
    assert_eq!(cursor_painted(&window, cx).row, 6);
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

#[gpui::test]
fn a_copy_to_plus_reaches_the_clipboard(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (_window, cx) = window_over(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("\" + y y");

    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let line_1 = VERSION_A.split_inclusive('\n').next();
    assert_eq!(copied.as_deref(), line_1);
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
    let core = TestCore::with_version_a();
    let unreadable = "keys.toml cannot be read: permission denied";
    let faulty = "name = \"mine\"\nparent = \"vim\"\n\n[[layer]]\nkeys.\"H\" = \"moov down\"\n";
    for (own, notice) in [
        (Err(unreadable.to_string()), unreadable),
        (
            Ok(faulty.to_string()),
            "keys.toml, line 5: no action named moov",
        ),
    ] {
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

/// A window made over `view`, for a repository folder named `sorcerer-ide`, drawn once.
fn window_over(
    view: View,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| DocumentWindow::new(view, "sorcerer-ide", window, cx))
}

/// The same in a window of 20 rows: 19 of text and the status row.
fn window_of_20_rows(
    view: View,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let (window, cx) = window_over(view, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));
    cx.run_until_parked();
    (window, cx)
}

fn last_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Painted {
    window.read_with(cx, |window, _| {
        window
            .painted()
            .cloned()
            .expect("the window has painted a frame")
    })
}

fn rows_asked(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> usize {
    window.read_with(cx, |window, _| window.rows_asked())
}

fn last_key(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<KeyPress> {
    window.read_with(cx, |window, _| window.last_key().cloned())
}

/// The number of the first line in the last painted frame, if it has one.
fn first_line_shown(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<usize> {
    last_painted(window, cx)
        .frame
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Line { line, .. } => Some(*line),
            Row::Header { .. } => None,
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

/// Presses a key as the system reports it, written as GPUI's tests write one: `shift-g->G` is the
/// `g` key with Shift, typing `G`. Nothing is filled in for a key written without what it types.
fn press_as_reported(cx: &mut VisualTestContext, keystroke: &'static str) {
    cx.simulate_event(key_down(keystroke));
}

/// The event of that press, as the key goes down.
fn key_down(keystroke: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse(keystroke).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

/// The colour the first `Keyword` run of the frame was painted in.
fn colour_of_the_first_keyword(painted: &Painted) -> gpui::Hsla {
    let (row, run) = painted
        .frame
        .rows
        .iter()
        .enumerate()
        .find_map(|(row, shown)| match shown {
            Row::Line { runs, .. } => runs
                .iter()
                .position(|run| run.colour == Colour::Keyword)
                .map(|run| (row, run)),
            Row::Header { .. } => None,
        })
        .expect("the frame holds a keyword");
    painted.rows[row][run].colour
}

fn text_of_the_last_row(painted: &Painted) -> String {
    text_of(painted.rows.last().expect("the status row was painted"))
}

fn text_of(row: &[PaintedRun]) -> String {
    row.iter().map(|run| run.text.as_str()).collect()
}

/// Whether two distances are the same, but for the rounding of adding up widths.
fn is_near(one: Pixels, other: Pixels) -> bool {
    (one - other).abs() < px(0.01)
}

/// The width of one ordinary character: that of the block cursor on the first one.
fn character_width(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Pixels {
    cursor_painted(window, cx).width
}

fn cursor_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> PaintedCursor {
    last_painted(window, cx).cursor.expect("a cursor to see")
}

/// The point `x` from the left, half way down row `row`.
fn on_row(row: usize, x: Pixels) -> Point<Pixels> {
    point(x, LINE_HEIGHT * (row as f32 + 0.5))
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, gpui::Modifiers::default());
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

/// A core serving in memory on a thread of its own, its disk holding version A at [`A_PATH`],
/// with the protocol beside it to ask the core's own answer to a request.
struct TestCore {
    core: InProcessCore,
    protocol: Arc<Protocol>,
}

impl TestCore {
    fn with_version_a() -> TestCore {
        TestCore::holding(VERSION_A)
    }

    /// The same with `text` in place of version A.
    fn holding(text: &str) -> TestCore {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(A_PATH, text);
        let workspace = Arc::new(workspace);
        let clock = FixedClock::at(SystemTime::UNIX_EPOCH);
        let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let protocol = Arc::new(Protocol::in_memory(
            Arc::clone(&workspace),
            agents,
            Arc::clone(&documents),
        ));
        let core = InProcessCore::serving(InProcessParts {
            protocol: Arc::clone(&protocol),
            workspace,
            documents,
            announced,
        })
        .unwrap();
        TestCore { core, protocol }
    }

    /// A view of `main` that has settled, with `show` to add at the top, coloured as the window
    /// colours it.
    fn settled_view(&self, show: &str) -> View {
        self.settled(View::opening(
            Some(show.to_string()),
            Box::new(GrammarColours::new()),
            default_mapping(),
        ))
    }

    /// `view`, which is about to open on `main`, once it has settled.
    fn settled(&self, mut view: View) -> View {
        let link = InProcessCoreLink::watching(&self.core, "main").unwrap();
        settle(&mut view, &link, WAIT).unwrap();
        view
    }

    /// The core's own text when asked for the file's own node of `file`, as the view asks it.
    fn refusal_of_the_file(&self, file: &str) -> String {
        let request = Request::Nodes {
            file: file.to_string(),
            kind: Some("file".to_string()),
            lines: None,
        };
        match answer(&self.protocol, request) {
            Reply::Refused(refusal) => refusal.text,
            Reply::Ok(answer) => panic!("expected a refusal, got {answer:?}"),
        }
    }
}
