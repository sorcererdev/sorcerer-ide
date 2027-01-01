//! The start page of an empty document: in the middle of the window, under the lists, and gone with the first block.
//! Each window has 19 rows for the page and the status row.
#![cfg(target_os = "macos")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, Pixels, TestAppContext, VisualTestContext, px, size};
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::start_page::StartPage;
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use support::{
    Settled, TestCore, cursor_painted, frames_until_it_rests, last_painted,
    moving_window_of_20_rows, text_of, window_of_20_rows,
};

const GREETING: &str = "         welcome to the sorcerer's abode";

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
    // The 15 lines of the page and the status row.
    assert_eq!(texts.len(), 16);
    assert_eq!(texts[6], GREETING);
    assert_eq!(texts[15], "main  no blocks");
    assert_eq!(painted.cursor, None);

    let letter = letter_width(&window, cx);
    let left = left_edge(&window, cx);
    let right = px(800.) - left - letter * 40.;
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

// --- The stars -------------------------------------------------------------------------------------

/// A window on the start page with the movement on, which a person has just come to.
fn window_in_front<'a>(
    core: &TestCore,
    cx: &'a mut TestAppContext,
) -> (Entity<DocumentWindow>, &'a mut VisualTestContext) {
    let (window, cx) = moving_window_of_20_rows(on_the_page(core), cx);
    leave(cx);
    come_back(cx);
    (window, cx)
}

fn leave(cx: &mut VisualTestContext) {
    cx.deactivate_window();
    cx.run_until_parked();
}

fn come_back(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}

/// What is painted of the page now, and nothing else.
fn page_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<StartPage> {
    last_painted(window, cx).frame.start_page
}

/// Counts from now on how often the window asks to be painted.
fn paints_asked(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    cx.update(|_, cx| {
        cx.observe(window, move |_, _| counted.set(counted.get() + 1))
            .detach();
    });
    count
}

/// 10 seconds pass, and nothing is painted.
fn assert_nothing_is_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) {
    let before = last_painted(window, cx);
    let paints = paints_asked(window, cx);
    for _ in 0..100 {
        wait(100, cx);
    }
    assert_eq!(paints.get(), 0);
    assert_eq!(last_painted(window, cx), before);
}

#[gpui::test]
fn the_stars_move_on_after_700_ms(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);
    let at_first = page_painted(&window, cx);

    wait(699, cx);
    assert_eq!(page_painted(&window, cx), at_first);
    wait(1, cx);
    let second = page_painted(&window, cx);
    assert_ne!(second, at_first);
    wait(700, cx);
    let third = page_painted(&window, cx);
    assert!(third != second && third != at_first);
}

#[gpui::test]
fn between_two_steps_nothing_is_painted(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);
    let paints = paints_asked(&window, cx);

    for _ in 0..35 {
        wait(100, cx);
    }

    assert_eq!(paints.get(), 5);
}

#[gpui::test]
fn they_are_still_while_the_window_is_not_in_front(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);
    wait(400, cx);

    leave(cx);
    assert_nothing_is_painted(&window, cx);

    let before = page_painted(&window, cx);
    come_back(cx);
    wait(699, cx);
    assert_eq!(page_painted(&window, cx), before);
    wait(1, cx);
    assert_ne!(page_painted(&window, cx), before);
}

#[gpui::test]
fn they_are_still_with_movement_off(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_of_20_rows(on_the_page(&core), cx);
    leave(cx);
    come_back(cx);

    assert_nothing_is_painted(&window, cx);
}

/// The program hears of the settings of macOS as the person comes back to the window, and before the window does.
#[gpui::test]
fn movement_that_is_switched_off_while_away_holds_at_once(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let Settled {
        view,
        link,
        messages,
    } = on_the_page(&core);
    let coloring = (async_channel::unbounded().0, async_channel::unbounded().1);
    let is_to_be_reduced = Rc::new(Cell::new(false));
    let asked = Rc::clone(&is_to_be_reduced);
    let (window, cx) = cx.add_window_view(|window, cx| {
        // As `start.rs` does.
        cx.observe_window_activation(window, move |_, _, cx| {
            cx.set_reduce_motion(asked.get());
        })
        .detach();
        DocumentWindow::new(view, link, messages, coloring, "sorcerer-ide", window, cx)
    });
    leave(cx);
    come_back(cx);
    let at_first = page_painted(&window, cx);
    wait(700, cx);
    assert_ne!(page_painted(&window, cx), at_first);

    leave(cx);
    is_to_be_reduced.set(true);
    come_back(cx);

    assert_nothing_is_painted(&window, cx);
}

#[gpui::test]
fn they_stop_with_the_first_block_and_under_the_panel(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);

    cx.simulate_keystrokes("space r");
    assert_nothing_is_painted(&window, cx);

    cx.simulate_keystrokes("q");
    let before = page_painted(&window, cx);
    assert!(before.is_some());
    wait(700, cx);
    assert_ne!(page_painted(&window, cx), before);

    cx.simulate_keystrokes("space n x enter");
    assert_eq!(page_painted(&window, cx), None);
    frames_until_it_rests(cx);
    assert_nothing_is_painted(&window, cx);
}

/// In a window of 25 rows the list of keys covers the drawing, and one of 10 rows has no room for it. The rest of the page may
/// show then.
#[gpui::test]
fn they_stop_while_no_star_is_in_sight(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);
    let assert_they_go_on = |cx: &mut VisualTestContext| {
        let before = page_painted(&window, cx);
        wait(700, cx);
        assert_ne!(page_painted(&window, cx), before);
    };

    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 25.));
    cx.simulate_keystrokes("space ?");
    assert!(last_painted(&window, cx).frame.keys.is_some());
    assert_nothing_is_painted(&window, cx);
    cx.simulate_keystrokes("space ?");
    assert_they_go_on(cx);

    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 10.));
    cx.run_until_parked();
    assert!(page_painted(&window, cx).is_some());
    assert_nothing_is_painted(&window, cx);
    resize_to(800., cx);
    assert_they_go_on(cx);
}

#[gpui::test]
fn keys_do_not_hold_the_stars_up(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_in_front(&core, cx);
    let at_first = page_painted(&window, cx);

    wait(400, cx);
    cx.simulate_keystrokes("v");
    assert_eq!(page_painted(&window, cx), at_first);
    wait(299, cx);
    assert_eq!(page_painted(&window, cx), at_first);
    wait(1, cx);
    assert_ne!(page_painted(&window, cx), at_first);
}
