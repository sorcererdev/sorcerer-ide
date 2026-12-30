//! The start page of an empty document: in the middle of the window, under the lists, and gone with the first block.
//! Each window has 19 rows for the page and the status row.
#![cfg(target_os = "macos")]

mod support;

use gpui::{Entity, Pixels, TestAppContext, VisualTestContext, px, size};
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use support::{
    Settled, TestCore, cursor_painted, last_painted, moving_window_of_20_rows, text_of,
    window_of_20_rows,
};

const GREETING: &str = "         the page is blank. begin a spell:";

/// A view of an empty document that has settled.
fn on_the_page(core: &TestCore) -> Settled {
    let colors = Box::new(GrammarColors::new());
    core.settled(View::opening(None, colors, default_mapping()))
}

/// How far from the left edge of the window the lines of the page start.
fn left_edge(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Pixels {
    let painted = last_painted(window, cx);
    MARGIN + painted.start_page_x.expect("the page is painted")
}

/// The width of one letter: how far the first one typed at the prompt moves its cursor.
fn letter_width(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Pixels {
    cx.simulate_keystrokes(":");
    let before = cursor_painted(window, cx).x;
    cx.simulate_keystrokes("q");
    let after = cursor_painted(window, cx).x;
    cx.simulate_keystrokes("escape");
    after - before
}

fn resize_to(width: f32, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(width), LINE_HEIGHT * 20.));
    cx.run_until_parked();
}

fn texts(painted: &Painted) -> Vec<String> {
    painted.rows.iter().map(|row| text_of(row)).collect()
}

// --- Where it is -----------------------------------------------------------------------------------

#[gpui::test]
fn the_page_is_painted_in_the_middle(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);

    let painted = last_painted(&window, cx);
    let texts = texts(&painted);
    // The 12 lines of the page and the status row.
    assert_eq!(texts.len(), 13);
    assert_eq!(texts[6], GREETING);
    assert_eq!(texts[12], "main  no blocks");
    assert_eq!(painted.cursor, None);

    let letter = letter_width(&window, cx);
    let left = left_edge(&window, cx);
    let right = px(800.) - left - letter * 42.;
    assert!((left - right).abs() < letter, "{left} {right}");
}

#[gpui::test]
fn it_follows_the_width_of_the_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);
    let before = left_edge(&window, cx);

    resize_to(1000., cx);

    let moved = left_edge(&window, cx) - before;
    assert!((moved - px(100.)).abs() < px(0.01), "{moved}");
}

#[gpui::test]
fn a_narrow_window_begins_at_its_left_edge(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);

    resize_to(200., cx);

    assert_eq!(left_edge(&window, cx), MARGIN);
}

/// The list of definitions leaves the first lines of the page, and those are where they were.
#[gpui::test]
fn the_list_is_painted_over_the_page(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);
    let before = last_painted(&window, cx);

    cx.simulate_keystrokes("space a n");
    cx.run_until_parked();

    let after = last_painted(&window, cx);
    let page = after.frame.start_page.as_ref().expect("the page is there");
    let choices = after.frame.choices.as_ref().expect("the list is open");
    let left = page.lines.len();
    assert!(left > 0 && !choices.rows.is_empty());
    assert_eq!(after.rows[..left], before.rows[..left]);
    assert_eq!(after.rows.len(), left + choices.rows.len() + 1);
    assert_eq!(after.start_page_x, before.start_page_x);
}

// --- How it goes -----------------------------------------------------------------------------------

#[gpui::test]
fn nothing_slides_when_the_page_goes(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = moving_window_of_20_rows(on_the_page(&core), cx);

    cx.simulate_keystrokes("space n x enter");

    let first = last_painted(&window, cx);
    assert_eq!(first.start_page_x, None);
    assert_eq!(texts(&first)[0], "x  lines 1-1  unsaved");
    assert_eq!(first.text_away, px(0.));
    assert_eq!(first.rows_beside, []);
}

#[gpui::test]
fn a_file_is_made_typed_in_and_saved(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);

    cx.simulate_keystrokes("space n s r c / n e w . r s enter i a escape");
    assert_eq!(texts(&last_painted(&window, cx))[1], "a");
    assert_eq!(core.disk.read("src/new.rs"), None);

    cx.simulate_keystrokes("space w");
    assert_eq!(core.disk.read("src/new.rs").as_deref(), Some("a"));
}
