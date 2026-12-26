//! The window: one element that paints the view's frame. Each test settles a view on a core served
//! in memory, its disk holding version A of `fixed_clock.rs`, and then makes the window over it.
#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{
    Entity, KeyDownEvent, Keystroke, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, WindowAppearance, point, px, size,
};
use sorcerer_ide_view::colour::GrammarColours;
use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_view::frame::{CursorShape, Row};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::link::in_process_core::InProcessCore;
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
use sorcerer_ide_window::frame_element::{LINE_HEIGHT, Painted};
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

/// A window made over `view`, for a repository folder named `sorcerer-ide`, drawn once.
fn window_over(
    view: View,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| DocumentWindow::new(view, "sorcerer-ide", window, cx))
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
    cx.simulate_event(ScrollEvent {
        position: point(px(10.), px(10.)),
        delta,
        ..ScrollEvent::default()
    });
}

/// A precise scroll of `distance` down the text: the system reports it as a negative `y`.
fn pixels_down(distance: Pixels) -> ScrollDelta {
    ScrollDelta::Pixels(point(px(0.), -distance))
}

/// Presses a key as the system reports it, written as GPUI's tests write one: `shift-g->G` is the
/// `g` key with Shift, typing `G`. Nothing is filled in for a key written without what it types.
fn press_as_reported(cx: &mut VisualTestContext, keystroke: &'static str) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(keystroke).unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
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
    painted
        .rows
        .last()
        .expect("the status row was painted")
        .iter()
        .map(|run| run.text.as_str())
        .collect()
}

/// A core serving in memory on a thread of its own, its disk holding version A at [`A_PATH`],
/// with the protocol beside it to ask the core's own answer to a request.
struct TestCore {
    core: InProcessCore,
    protocol: Arc<Protocol>,
}

impl TestCore {
    fn with_version_a() -> TestCore {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(A_PATH, VERSION_A);
        let workspace = Arc::new(workspace);
        let clock = FixedClock::at(SystemTime::UNIX_EPOCH);
        let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let protocol = Arc::new(Protocol::in_memory(workspace, agents, documents));
        let core = InProcessCore::serving(Arc::clone(&protocol)).unwrap();
        TestCore { core, protocol }
    }

    /// A view of `main` that has settled, with `show` to add at the top, coloured as the window
    /// colours it.
    fn settled_view(&self, show: &str) -> View {
        let link = InProcessCoreLink::watching(&self.core, "main").unwrap();
        let mut view = View::opening(
            Some(show.to_string()),
            Box::new(GrammarColours::new()),
            default_mapping(),
        );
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
