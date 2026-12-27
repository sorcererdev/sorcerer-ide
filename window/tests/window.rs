//! The window: one element that paints the view's frame. Each test settles a view on a core served
//! in memory, its disk holding version A of `fixed_clock.rs`, and then makes the window over it.
#![cfg(target_os = "macos")]

use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{self, Poll, Wake};
use std::time::{Duration, Instant, SystemTime};

use async_channel::{Receiver, Sender};
use gpui::{
    Bounds, ClipboardItem, Context, Entity, EntityInputHandler, InputEvent, KeyDownEvent,
    Keystroke, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, Window, WindowAppearance, point, px, size,
};
use sorcerer_ide_view::colour::GrammarColours;
use sorcerer_ide_view::colour::colours::{Colour, Colours, Span};
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::link::asked_on_a_thread::AskedOnAThread;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::{FromTheLink, Reading, read_for_ever, read_with_pauses};
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::sorcerer_ide::agents::main::Agents;
use sorcerer_ide_view::sorcerer_ide::documents::main::Documents;
use sorcerer_ide_view::sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide_view::sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide_view::sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide_view::sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{LinkError, Message, Reply, Request};
use sorcerer_ide_view::sorcerer_ide::workspace::commands::replace_node::{
    ReplaceNodeRequest, replace_node,
};
use sorcerer_ide_view::sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide_view::sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, FilePath, HeldNode, SessionNumber};
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::{Painted, PaintedCursor};
use sorcerer_ide_window::messages::{Arrivals, Come, tell_the_window};
use sorcerer_ide_window::painted_rows::PaintedRun;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use sorcerer_ide_window::start::view_with_the_mapping;
use sorcerer_ide_window::text_input::{byte_range_of, utf16_range_of};
use sorcerer_ide_window::theme::Theme;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
const VERSION_A: &str = include_str!("../../tests/fixtures/fixed_clock_a.rs.txt");

/// The path of version A from the repository's root.
const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// How long a test waits for any one reply before it fails: far longer than an answer in memory
/// takes, so it never decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

/// The first line of the function `now` of version A.
const NOW: &str = "fn now(&self) -> SystemTime {";

/// The status row while the core is gone.
const GONE: &str = "the core is not answering; trying again";

/// A person's own mapping, with a sequence of two letters bound where they type.
const J_K: &str = r#"
name = "mine"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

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

// --- Typing, and what the core tells ---------------------------------------------------------------

/// The frame painted next after a key already holds what the key typed.
#[gpui::test]
fn a_key_is_in_the_next_frame(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    let painted = cx.update(|system, cx| {
        for keystroke in ["i", "x"] {
            system.dispatch_keystroke(Keystroke::parse(keystroke).unwrap(), cx);
        }
        system.draw(cx).clear(cx);
        window.read(cx).painted().cloned().unwrap()
    });

    assert_eq!(text_of(&painted.rows[1]), "xone");
}

#[gpui::test]
fn every_key_typed_is_shown_and_sent_once(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i a j k space");

    assert_eq!(row_painted(1, &window, cx), "ajk one");
    assert_eq!(link.texts_typed(), ["a", "j", "k", " "]);
}

/// The keys of a sequence come to the view as keys, and never as text of the input method.
#[gpui::test]
fn a_sequence_bound_where_a_person_types_works(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let (window, cx) = window_of_20_rows(core.settled(view), cx);

    cx.simulate_keystrokes("i a j k");

    assert_eq!(row_painted(1, &window, cx), "aone");
    let cursor = cursor_painted(&window, cx);
    assert_eq!((cursor.shape, cursor.x), (CursorShape::Block, px(0.)));
}

#[gpui::test]
fn an_agent_s_change_is_painted_with_no_key(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));

    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    link.bring_a_message();
    cx.run_until_parked();

    assert!(all_rows_painted(&window, cx).contains("// by an agent"));
}

/// With a core that does not answer, the key returns and the window paints what it has. The reply is
/// shown when it comes, with no key pressed.
#[gpui::test]
fn a_late_reply_does_not_hold_the_window(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    link.answers(Answers::WhenBrought);

    cx.simulate_keystrokes("i x y");
    assert_eq!(row_painted(1, &window, cx), "one");
    assert_eq!(link.texts_typed(), ["x"], "the `y` waits in the view");

    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(1, &window, cx), "xone");
    assert_eq!(link.texts_typed(), ["x", "y"]);

    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(1, &window, cx), "xyone");
}

#[gpui::test]
fn the_clipboard_is_pasted(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.write_to_clipboard(ClipboardItem::new_string("x\n".to_string()));

    cx.simulate_keystrokes("\" + p");

    assert_eq!(row_painted(1, &window, cx), "one");
    assert_eq!(row_painted(2, &window, cx), "x");
}

/// A clipboard that is empty, or holds a picture, is answered too, or every later key would wait.
#[gpui::test]
fn a_clipboard_with_no_text_holds_nothing_up(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("\" + p i x");

    assert_eq!(row_painted(1, &window, cx), "xone");
}

/// The document is read again 250 ms after the first change that leaves it in doubt whether the text is
/// saved, although others follow in the meantime.
#[gpui::test]
fn a_moment_is_not_begun_again_by_each_push(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Person, "unsaved from the start");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_over(settled, cx);

    for (comment, readings_after_100_ms) in [("a", 0), ("b", 0), ("c", 1)] {
        core.change_now(Author::Person, comment);
        link.bring_a_message();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(link.readings(), readings_after_100_ms, "after `{comment}`");
    }
}

#[gpui::test]
fn another_link_takes_the_place_of_a_closed_one(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let first = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    first.tell(FromTheLink::Closed);
    cx.run_until_parked();
    assert_eq!(text_of_the_last_row(&last_painted(&window, cx)), GONE);
    cx.simulate_keystrokes("x");
    assert_eq!(row_painted(1, &window, cx), "one");

    let watching = InProcessCoreLink::watching(&core.core, "main").unwrap();
    let second = Arc::new(TestLink::of(watching, first.messages.clone()));
    second.tell(FromTheLink::TryingAgain);
    second.tell(FromTheLink::Opened(second.clone()));
    second.bring_the_reply();
    cx.run_until_parked();
    cx.simulate_keystrokes("i y");

    assert_eq!(row_painted(1, &window, cx), "yone");
    assert_eq!(
        text_of_the_last_row(&last_painted(&window, cx)),
        "main  1 block"
    );
    assert_eq!(second.texts_typed(), ["y"]);
    assert!(first.texts_typed().is_empty());
}

/// The request is lost, and the reading tells of the close right after.
#[gpui::test]
fn a_request_that_fails_is_no_fault(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    link.answers(Answers::Never);

    cx.simulate_keystrokes("i x");
    assert_eq!(row_painted(1, &window, cx), "one");
    link.tell(FromTheLink::Closed);
    cx.run_until_parked();

    assert!(text_of_the_last_row(&last_painted(&window, cx)).starts_with(GONE));
}

/// The thread reads the core itself here. It ends with the window, although the core has nothing to say: it is
/// silent, and the window closes the link as it goes.
#[gpui::test]
fn the_reading_ends_once_the_window_is_closed(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let core = TestCore::with_version_a();
    let Settled { view, link, .. } = core.settled_view(A_PATH);
    let (messages, for_the_window) = async_channel::unbounded();
    let (has_ended, reading_ends) = std::sync::mpsc::channel();
    let read = Arc::clone(&link);
    std::thread::spawn(move || {
        let never = || Err(LinkError::NoCore);
        read_for_ever(read, never, Duration::ZERO, tell_the_window(messages));
        has_ended.send(()).unwrap();
    });
    let settled = Settled {
        view,
        link,
        messages: for_the_window,
    };
    let (window, cx) = window_over(settled, cx);

    drop(window);
    cx.simulate_keystrokes(": q enter");
    cx.run_until_parked();

    assert_eq!(reading_ends.recv_timeout(WAIT), Ok(()));
}

/// The thread that writes cannot write the `x`. It closes the link, so the reading tells of that and
/// connects again, and the window says that the `x` is in doubt.
#[gpui::test]
fn a_request_that_cannot_be_written_ends_the_connection(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let Settled {
        view,
        link,
        messages,
    } = core.settled_view(A_PATH);
    link.answers(Answers::Never);
    let told_by = link.messages.clone();
    let asked: Arc<dyn CoreLink> = Arc::new(AskedOnAThread::over(link));
    let (window, cx) = window_on(view, Arc::clone(&asked), messages, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    cx.simulate_keystrokes("i x");
    let connect = || -> Result<Arc<dyn CoreLink>, LinkError> {
        let watching = InProcessCoreLink::watching(&core.core, "main")?;
        Ok(Arc::new(TestLink::of(watching, told_by.clone())))
    };
    read_with_pauses(
        asked,
        connect,
        || {},
        |told| {
            let is_the_document = matches!(told, FromTheLink::Message(_));
            told_by.try_send(told).unwrap();
            if is_the_document {
                Reading::Ends
            } else {
                Reading::GoesOn
            }
        },
    );
    cx.run_until_parked();

    assert_eq!(
        text_of_the_last_row(&last_painted(&window, cx)),
        "main  1 block. Look at the last thing you typed"
    );
    cx.simulate_keystrokes("y");
    assert_eq!(row_painted(1, &window, cx), "yone");
}

/// 60 changes of an agent came before the reply, and the view takes 1 ms or more for each. The key returns
/// after 4 ms of them. The window's task then takes the others, some at a time, with the event loop's turn
/// in between.
#[gpui::test]
fn many_messages_do_not_hold_the_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let clock = cx.dispatcher.scheduler().clock();
    let colours = SlowColours(move || clock.advance(Duration::from_millis(1)));
    let view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(colours),
        default_mapping(),
    );
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));
    cx.simulate_keystrokes("i");
    for number in 1..=60 {
        core.change_now(
            Author::Session(SessionNumber::FIRST),
            &format!("change {number}"),
        );
    }

    let event = key_down("alt-space->\u{a0}").to_platform_input();
    cx.update(|window, cx| window.dispatch_event(event, cx));
    let left_by_the_key = link.messages.len();
    assert!((1..61).contains(&left_by_the_key), "{left_by_the_key}");
    cx.run_until_parked();
    let left_by_a_turn = link.messages.len();
    assert!(
        (1..left_by_the_key).contains(&left_by_a_turn),
        "{left_by_a_turn}"
    );

    for _ in 0..200 {
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
    }
    assert!(link.messages.is_empty());
    assert!(all_rows_painted(&window, cx).contains("// change 60"));
    assert_eq!(row_painted(1, &window, cx).chars().next(), Some(' '));
    assert_eq!(
        link.readings(),
        0,
        "a change out of its order is asked for again"
    );
}

/// GPUI refuses a change while another is being made. What came then is heard after it, and so is all that
/// comes later.
#[gpui::test]
fn a_change_refused_once_loses_no_message(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));
    let executor = cx.executor();

    for comment in ["the first", "the second"] {
        core.change_now(Author::Session(SessionNumber::FIRST), comment);
        link.bring_a_message();
        cx.update(|_, _| executor.run_until_parked());
        assert!(!all_rows_painted(&window, cx).contains(comment));
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        assert!(all_rows_painted(&window, cx).contains(comment));
    }
}

/// The same for the moment that the view waits for before it reads the document again.
#[gpui::test]
fn a_moment_that_ends_during_a_change_is_not_lost(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Person, "unsaved from the start");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_over(settled, cx);
    core.change_now(Author::Person, "a");
    link.bring_a_message();
    cx.run_until_parked();
    let executor = cx.executor();

    cx.update(|_, _| {
        executor.advance_clock(Duration::from_millis(250));
        executor.run_until_parked();
    });
    assert_eq!(link.readings(), 0);
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();

    assert_eq!(link.readings(), 1);
}

/// While the wait for the echo lasts a message wakes that and not the listening task. After it the task is
/// woken, to wait for the next one.
#[test]
fn a_message_wakes_the_one_that_waited_last() {
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let (listener, echo) = (Arc::<Wakes>::default(), Arc::<Wakes>::default());
    let (for_the_listener, for_the_echo) = (listener.clone().into(), echo.clone().into());
    let mut listener_polled = task::Context::from_waker(&for_the_listener);
    let mut echo_polled = task::Context::from_waker(&for_the_echo);

    let mut listening = pin!(arrivals.wait());
    assert!(listening.as_mut().poll(&mut listener_polled).is_pending());
    let mut waiting = pin!(arrivals.wait_before_the_listener());
    assert!(waiting.as_mut().poll(&mut echo_polled).is_pending());
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    assert_eq!((listener.so_far(), echo.so_far()), (0, 1));
    assert!(waiting.as_mut().poll(&mut echo_polled).is_ready());
    assert!(arrivals.take().is_some());

    arrivals.wake_the_listener();
    assert_eq!(listener.so_far(), 1);
    assert!(listening.as_mut().poll(&mut listener_polled).is_pending());
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    assert_eq!((listener.so_far(), echo.so_far()), (2, 1));
    assert!(listening.as_mut().poll(&mut listener_polled).is_ready());
}

/// The wait for the echo can end with a message there that it has no time for. The other one then finds it,
/// before those that came later, and the end only after them all.
#[test]
fn a_message_that_was_waited_for_and_not_taken_is_still_there() {
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let mut polled = task::Context::from_waker(task::Waker::noop());
    messages.try_send(FromTheLink::Closed).unwrap();
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    drop(messages);

    let mut waited = || {
        let first = pin!(arrivals.wait_before_the_listener()).poll(&mut polled);
        let second = pin!(arrivals.wait()).poll(&mut polled);
        assert_eq!(first, second);
        first
    };

    assert_eq!(waited(), Poll::Ready(Come::AMessage));
    assert!(matches!(arrivals.take(), Some(FromTheLink::Closed)));
    assert_eq!(waited(), Poll::Ready(Come::AMessage));
    assert!(matches!(arrivals.take(), Some(FromTheLink::TryingAgain)));
    assert_eq!(waited(), Poll::Ready(Come::TheEnd));
}

/// The window went while a link was on its way to it. The threads that hold the link end with it.
#[test]
fn a_link_that_the_window_never_took_is_closed() {
    let core = TestCore::with_version_a();
    let link: Arc<dyn CoreLink> =
        Arc::new(InProcessCoreLink::watching(&core.core, "main").unwrap());
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let opened = FromTheLink::Opened(Arc::clone(&link));
    messages.try_send(opened).unwrap();

    drop(arrivals);

    assert!(messages.is_closed());
    let document = Request::DocumentText {
        document: "main".to_string(),
    };
    assert_eq!(link.ask(&document), Err(LinkError::NoCore));
}

// --- The system's input method ---------------------------------------------------------------------

#[gpui::test]
fn a_composition_reaches_the_view_as_one_text(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");

    compose(&window, cx, "´");
    assert!(link.texts_typed().is_empty());
    end_with(&window, cx, "é");

    assert_eq!(link.texts_typed(), ["é"]);
    assert_eq!(row_painted(1, &window, cx), "éone");
    assert_eq!(last_painted(&window, cx).composition, None);
}

#[gpui::test]
fn a_composition_is_painted_at_the_cursor_which_goes_after_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes("l i");

    compose(&window, cx, "ab");

    let painted = last_painted(&window, cx);
    let (composition, cursor) = (painted.composition.unwrap(), painted.cursor.unwrap());
    assert_eq!((composition.row, composition.text.as_str()), (1, "ab"));
    assert!(is_near(composition.x, width));
    assert!(is_near(composition.width, width * 2.));
    assert_eq!((cursor.row, cursor.shape), (1, CursorShape::Bar));
    assert!(is_near(cursor.x, width * 3.));
    assert_eq!(text_of(&painted.rows[1]), "one", "it is not in the text");
}

#[gpui::test]
fn a_composition_in_the_prompt_is_painted_at_its_end(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes(": a");

    compose(&window, cx, "´");

    let composition = last_painted(&window, cx).composition.unwrap();
    assert_eq!(composition.row, 19);
    assert!(is_near(composition.x, width * 2.));
}

#[test]
fn utf16_ranges_are_bytes() {
    let line = "a€𝄞b";
    for (units, bytes) in [
        (0..1, 0..1),
        (1..2, 1..4),
        (2..4, 4..8),
        (4..5, 8..9),
        (5..5, 9..9),
    ] {
        assert_eq!(byte_range_of(line, units.clone()), bytes);
        assert_eq!(utf16_range_of(line, bytes), units);
    }
    assert_eq!(byte_range_of(line, 2..3), 4..4, "within a character");
    assert_eq!(byte_range_of(line, 4..90), 8..9, "past the end");
}

/// The line is `a€b` with the head on the `b`, and `𝄞` is being composed there.
#[gpui::test]
fn the_input_method_is_told_of_the_line_with_the_composition_in_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("a€b\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes("l l i");
    compose(&window, cx, "𝄞");
    let composition = last_painted(&window, cx).composition.unwrap();

    by_the_input_method(&window, cx, |document, window, cx| {
        assert_eq!(document.marked_text_range(window, cx), Some(2..4));
        let selected = document.selected_text_range(false, window, cx).unwrap();
        assert_eq!(selected.range, 4..4);

        let mut adjusted = None;
        let text = document.text_for_range(1..90, &mut adjusted, window, cx);
        assert_eq!((text.as_deref(), adjusted), (Some("€𝄞b"), Some(1..5)));

        let element = Bounds::new(point(px(10.), px(0.)), size(px(800.), px(400.)));
        for (range, x) in [
            (2..4, composition.x),
            (4..4, composition.x + composition.width),
        ] {
            let bounds = document
                .bounds_for_range(range, element, window, cx)
                .unwrap();
            assert!(is_near(bounds.origin.x, x + px(10.)));
            assert_eq!(bounds.origin.y, LINE_HEIGHT);
        }
    });
    assert!(composition.x > width);
}

#[gpui::test]
fn an_input_method_gets_no_command_keys(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let takes_text = |cx: &mut VisualTestContext| {
        by_the_input_method(&window, cx, |document, window, cx| {
            let selected = document.selected_text_range(false, window, cx);
            let accepts = document.accepts_text_input(window, cx);
            assert_eq!(selected.is_some(), accepts);
            accepts
        })
    };

    assert!(!takes_text(cx));
    cx.simulate_keystrokes("i");
    assert!(takes_text(cx));
    cx.simulate_keystrokes("escape");
    assert!(!takes_text(cx));
}

/// GPUI reports a dead key as one that types its accent. The system must have it, or no letter would ever
/// get that accent. GPUI does not say which keys are dead, so every key that would only type goes there.
#[gpui::test]
fn a_key_that_only_types_goes_on_to_the_system(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_of_20_rows(settled, cx);
    assert!(!goes_on(cx, key_down("alt-e->´")), "a command key stays");

    cx.simulate_keystrokes("i");
    for (keystroke, goes) in [
        ("alt-e->´", true),
        ("alt-f->ƒ", true),
        ("'->'", true),
        ("a->a", true),
        // The dead key of the Greek layout.
        (";->\u{384}", true),
        ("enter->\n", false),
        ("j->j", false),
    ] {
        assert_eq!(goes_on(cx, key_down(keystroke)), goes, "{keystroke}");
    }
    assert_eq!(link.texts_typed().concat(), "\n", "the view got no other");

    cx.simulate_keystrokes("escape");
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("o");
    assert!(goes_on(cx, key_down("alt-e->´")), "while the `o` waits");
    for keystroke in ["\"->\"", "a->a"] {
        let stays = !goes_on(cx, key_down(keystroke));
        assert!(stays, "{keystroke} may be a command");
    }
}

/// The system gives back as text every key that makes no accent.
#[gpui::test]
fn a_key_that_goes_to_the_system_is_typed_once(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i alt-f->ƒ '->' a");

    assert_eq!(row_painted(1, &window, cx), "ƒ'aone");
    assert_eq!(link.texts_typed(), ["ƒ", "'", "a"]);
}

/// The system would offer the accents of a letter that is held down.
#[gpui::test]
fn a_key_held_down_does_not_go_on(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");

    for keystroke in ["e->e", "alt-f->ƒ"] {
        assert!(!goes_on(cx, held_down(keystroke)));
    }

    assert_eq!(row_painted(1, &window, cx), "eƒone");
}

/// The view knows the key by its name, and the system would make a no-break space of the one with Option.
#[gpui::test]
fn a_space_is_a_plain_one_with_option_too(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");

    for keystroke in ["space-> ", "alt-space->\u{a0}"] {
        assert!(!goes_on(cx, key_down(keystroke)), "{keystroke}");
    }

    assert_eq!(row_painted(1, &window, cx), "  one");
}

/// Some keys of Indian and Arabic layouts type two characters or more. No binding names such a key, so the
/// system has it whatever the view does, and gives the text back whole.
#[gpui::test]
fn a_key_that_types_several_characters_types_them_all(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("k->லா i k->லா");
    assert_eq!(row_painted(1, &window, cx), "லாone");

    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("a k->லா");
    link.bring_the_reply();
    link.answers(Answers::AtOnce);
    cx.run_until_parked();
    cx.simulate_keystrokes("b");
    assert_eq!(row_painted(1, &window, cx), "லாaலாbone");
}

/// GPUI reports the letter without caps lock. One that goes to the system comes back raised, and one that
/// stays is raised here.
#[gpui::test]
fn caps_lock_raises_the_letters_that_stay(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_capslock_change(true);

    // A command: `G`, which goes to the last line, and not the first `g` of `g g`.
    cx.simulate_keystrokes("g->g");
    assert_eq!(cursor_painted(&window, cx).row, 2);
    assert_eq!(last_key(&window, cx).unwrap().typed, Some('G'));
    press_as_reported(cx, "shift-g->G");
    assert_eq!(last_key(&window, cx).unwrap().typed, Some('G'));

    // Where a person types: one held down, and one that waits its turn.
    cx.simulate_keystrokes("i");
    assert!(goes_on(cx, key_down("a->a")), "the system raises it");
    assert!(!goes_on(cx, held_down("a->a")));
    assert_eq!(row_painted(2, &window, cx), "Atwo");
    link.answers(Answers::WhenBrought);
    end_with(&window, cx, "B");
    assert!(!goes_on(cx, key_down("é->é")), "it waits its turn");
    cx.simulate_capslock_change(false);
    assert!(!goes_on(cx, key_down("c->c")));
    link.answers(Answers::AtOnce);
    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(2, &window, cx), "ABÉctwo");
}

/// `a` goes by the system, and while its reply is awaited `b` and `j` stay keys, `é` is composed, and `c`
/// is a key again.
#[gpui::test]
fn letters_keep_their_order_whichever_way_each_one_comes(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i x j y j j z");
    assert_eq!(row_painted(1, &window, cx), "xjyjjzone");

    link.answers(Answers::WhenBrought);
    assert!(goes_on(cx, key_down("a->a")));
    end_with(&window, cx, "a");
    for stays in ["b->b", "j->j"] {
        assert!(!goes_on(cx, key_down(stays)), "{stays}");
    }
    assert!(goes_on(cx, key_down("alt-e->´")));
    compose(&window, cx, "´");
    end_with(&window, cx, "é");
    assert!(!goes_on(cx, key_down("c->c")));

    link.answers(Answers::AtOnce);
    link.bring_the_reply();
    cx.run_until_parked();
    cx.simulate_keystrokes("d j k");
    assert_eq!(row_painted(1, &window, cx), "xjyjjzabjécdone");
    assert_eq!(cursor_painted(&window, cx).shape, CursorShape::Block);
}

#[gpui::test]
fn a_composition_that_the_system_unmarks_is_typed(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");
    compose(&window, cx, "´");

    by_the_input_method(&window, cx, |document, window, cx| {
        document.unmark_text(window, cx);
        document.unmark_text(window, cx);
    });

    assert_eq!(row_painted(1, &window, cx), "´one");
}

/// The view gives a composition up on a click, say. The system may not know, and
/// may give the marked text back later.
#[gpui::test]
fn a_composition_the_view_gave_up_is_marked_no_more_and_not_typed(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");
    compose(&window, cx, "´");

    click(cx, on_row(2, px(1.)));
    let marked = by_the_input_method(&window, cx, |document, window, cx| {
        document.marked_text_range(window, cx)
    });
    assert_eq!(marked, None);
    end_with(&window, cx, "´");
    assert!(link.texts_typed().is_empty());

    end_with(&window, cx, "´");
    assert_eq!(link.texts_typed(), ["´"], "typed anew it is text again");
}

/// A correction of a word that was typed before, say. Put in at the cursor it would stand beside that word.
#[gpui::test]
fn text_for_another_place_than_the_cursor_is_left_out(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");

    by_the_input_method(&window, cx, |document, window, cx| {
        document.replace_text_in_range(Some(1..2), "x", window, cx);
        document.replace_and_mark_text_in_range(None, "´", None, window, cx);
        document.replace_and_mark_text_in_range(Some(1..3), "x", None, window, cx);
    });
    assert!(link.texts_typed().is_empty());
    assert_eq!(last_painted(&window, cx).composition, None);

    by_the_input_method(&window, cx, |document, window, cx| {
        document.replace_and_mark_text_in_range(None, "´", None, window, cx);
        document.replace_text_in_range(Some(0..1), "é", window, cx);
    });
    assert_eq!(link.texts_typed(), ["é"], "that is the composition's place");
}

/// A window made over `view`, for a repository folder named `sorcerer-ide`, drawn once.
fn window_over(
    settled: Settled,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let Settled {
        view,
        link,
        messages,
    } = settled;
    window_on(view, link, messages, cx)
}

/// The same for a view settled on any `link`.
fn window_on(
    view: View,
    link: Arc<dyn CoreLink>,
    messages: Receiver<FromTheLink>,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    // The wait for the echo looks once at what has come, and takes no time.
    cx.executor().set_block_on_ticks(1..=1);
    cx.add_window_view(|window, cx| {
        DocumentWindow::new(view, link, messages, "sorcerer-ide", window, cx)
    })
}

/// The same in a window of 20 rows: 19 of text and the status row.
fn window_of_20_rows(
    settled: Settled,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let (window, cx) = window_over(settled, cx);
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

/// The event of that key as it repeats, held down.
fn held_down(keystroke: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        is_held: true,
        ..key_down(keystroke)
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

/// The text painted on row `row`; row 1 is the first line of the document.
fn row_painted(row: usize, window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> String {
    text_of(&last_painted(window, cx).rows[row])
}

fn all_rows_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> String {
    let rows = last_painted(window, cx).rows;
    let texts: Vec<String> = rows.iter().map(|row| text_of(row)).collect();
    texts.join("\n")
}

/// Has the system's input method do `what` to the window, and lets the window paint.
fn by_the_input_method<Given>(
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
    what: impl FnOnce(&mut DocumentWindow, &mut Window, &mut Context<DocumentWindow>) -> Given,
) -> Given {
    let given =
        cx.update(|system, cx| window.update(cx, |document, cx| what(document, system, cx)));
    cx.run_until_parked();
    given
}

/// The input method marks `text`: that is the open composition from now on.
fn compose(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext, text: &str) {
    by_the_input_method(window, cx, |document, window, cx| {
        document.replace_and_mark_text_in_range(None, text, None, window, cx);
    });
}

/// The input method ends the composition with `text`.
fn end_with(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext, text: &str) {
    by_the_input_method(window, cx, |document, window, cx| {
        document.replace_text_in_range(None, text, window, cx);
    });
}

/// Whether the system gets the key after the window has seen it.
fn goes_on(cx: &mut VisualTestContext, event: KeyDownEvent) -> bool {
    let event = event.to_platform_input();
    let result = cx.update(|window, cx| window.dispatch_event(event, cx));
    cx.run_until_parked();
    result.propagate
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
    workspace: Arc<Workspace>,
}

/// A settled view, the link it settled on, and what the window is to be told of that link.
struct Settled {
    view: View,
    link: Arc<TestLink>,
    messages: Receiver<FromTheLink>,
}

/// What a link does with a request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answers {
    /// The reply is there for the window before `ask` returns.
    AtOnce,
    /// The core has the request, and the window gets the reply when the test brings it.
    WhenBrought,
    /// The request fails, as on a connection that is closing.
    Never,
}

/// A link to the core that no thread reads: the test itself brings the messages to the window, so that it
/// decides when each comes. It records what is asked on it.
struct TestLink {
    link: InProcessCoreLink,
    messages: Sender<FromTheLink>,
    answers: Mutex<Answers>,
    asked: Mutex<Vec<Request>>,
}

impl TestLink {
    fn of(link: InProcessCoreLink, messages: Sender<FromTheLink>) -> TestLink {
        TestLink {
            link,
            messages,
            answers: Mutex::new(Answers::AtOnce),
            asked: Mutex::default(),
        }
    }

    fn answers(&self, answers: Answers) {
        *self.answers.lock().unwrap() = answers;
    }

    /// The window is told this, as the reading thread would tell it.
    fn tell(&self, told: FromTheLink) {
        self.messages.try_send(told).expect("the window is there");
    }

    /// Brings the messages up to the next reply, with the pushes before it.
    fn bring_the_reply(&self) {
        while !self.bring_a_message() {}
    }

    /// Brings one message, and says whether it is a reply.
    fn bring_a_message(&self) -> bool {
        let until = Some(Instant::now() + WAIT);
        let message = self.link.next(until).unwrap().expect("a message comes");
        let is_a_reply = matches!(message, Message::Reply(_));
        self.tell(FromTheLink::Message(message));
        is_a_reply
    }

    /// The text of each edit asked for on this link.
    fn texts_typed(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter_map(|request| match request {
                Request::TypeInBlocks { edits, .. } => Some(edits),
                _ => None,
            })
            .map(|edits| edits.iter().map(|edit| edit.text.as_str()).collect())
            .collect()
    }

    /// How often the document was read again.
    fn readings(&self) -> usize {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|request| matches!(request, Request::DocumentText { .. }))
            .count()
    }
}

impl CoreLink for TestLink {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        let answers = *self.answers.lock().unwrap();
        if answers == Answers::Never {
            return Err(LinkError::NoCore);
        }
        self.asked.lock().unwrap().push(request.clone());
        self.link.ask(request)?;
        if answers == Answers::AtOnce {
            self.bring_the_reply();
        }
        Ok(())
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        self.link.next(until)
    }

    fn close(&self) {
        self.link.close();
    }
}

/// Colours a text plain, and does what it holds each time: a test moves its clock there, so that taking a
/// change takes time.
struct SlowColours<Passes>(Passes);

impl<Passes: Fn() + Send> Colours for SlowColours<Passes> {
    fn colour(&self, _file: &str, _text: &str) -> Vec<Span> {
        (self.0)();
        Vec::new()
    }
}

/// How often a task was woken.
#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wakes {
    fn so_far(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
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
            workspace: Arc::clone(&workspace),
            documents,
            announced,
        })
        .unwrap();
        TestCore {
            core,
            protocol,
            workspace,
        }
    }

    /// A view of `main` that has settled, with `show` to add at the top, coloured as the window
    /// colours it.
    fn settled_view(&self, show: &str) -> Settled {
        self.settled(View::opening(
            Some(show.to_string()),
            Box::new(GrammarColours::new()),
            default_mapping(),
        ))
    }

    /// `view`, which is about to open on `main`, once it has settled.
    fn settled(&self, mut view: View) -> Settled {
        let link = InProcessCoreLink::watching(&self.core, "main").unwrap();
        settle(&mut view, &link, WAIT).unwrap();
        let (messages, for_the_window) = async_channel::unbounded();
        Settled {
            view,
            link: Arc::new(TestLink::of(link, messages)),
            messages: for_the_window,
        }
    }

    /// Has `author` put a comment in the function `now` of version A. The push of it is on its way to every
    /// link that watches when this returns.
    fn change_now(&self, author: Author, comment: &str) {
        let file = FilePath::new(A_PATH).unwrap();
        let every_node = NodesRequest {
            file: file.clone(),
            kind: None,
            lines: None,
        };
        let now = nodes(&self.workspace, &every_node)
            .unwrap()
            .into_iter()
            .find(|node| node.first_line == NOW)
            .expect("version A holds `now`");
        let request = ReplaceNodeRequest {
            node: HeldNode {
                position: now.id.position,
                version: HexStart::parse(&now.id.version.to_string()).unwrap(),
                hash: HexStart::parse(&now.id.hash.to_string()).unwrap(),
            },
            file,
            text: format!("{NOW}\n        // {comment}\n        self.time\n    }}"),
            author,
        };
        replace_node(&self.workspace, &request).unwrap();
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
