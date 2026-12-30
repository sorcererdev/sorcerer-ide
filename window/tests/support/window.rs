//! The window a test makes over a settled view, what it has painted, and a click on it.

use std::sync::{Arc, mpsc};

use std::time::Duration;

use async_channel::Receiver;
use gpui::{Entity, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use sorcerer_ide_view::input::Colored;
use sorcerer_ide_view::keys::key::KeyPress;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::coloring::Coloring;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::{Painted, PaintedCursor};
use sorcerer_ide_window::painted_rows::PaintedRun;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};

use super::core::{Settled, WAIT};

/// A window made over `view`, for a repository folder named `sorcerer-ide`, drawn once.
pub fn window_over(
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
pub fn window_on(
    view: View,
    link: Arc<dyn CoreLink>,
    messages: Receiver<FromTheLink>,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    window_of(view, link, messages, colored_by_nobody(), cx)
}

/// The window over `settled` whose long blocks are colored at the other ends of `coloring`.
pub fn window_colored_by(
    coloring: Coloring,
    settled: Settled,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let Settled {
        view,
        link,
        messages,
    } = settled;
    window_of(view, link, messages, coloring, cx)
}

fn window_of(
    view: View,
    link: Arc<dyn CoreLink>,
    messages: Receiver<FromTheLink>,
    coloring: Coloring,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    // The wait for the echo looks once at what has come, and takes no time.
    cx.executor().set_block_on_ticks(1..=1);
    // Nothing moves but in the tests of that.
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.add_window_view(|window, cx| {
        DocumentWindow::new(view, link, messages, coloring, "sorcerer-ide", window, cx)
    })
}

/// The window's ends of a thread that has ended: a long block stays as it is.
fn colored_by_nobody() -> Coloring {
    (async_channel::unbounded().0, async_channel::unbounded().1)
}

/// The next answer of a thread that colors, once it is there.
pub fn next_answer(answers: &Receiver<Colored>) -> Colored {
    let answers = answers.clone();
    let (tells, told) = mpsc::channel();
    std::thread::spawn(move || tells.send(answers.recv_blocking()));
    told.recv_timeout(WAIT)
        .expect("an answer comes")
        .expect("the thread is there")
}

/// The same in a window of 20 rows: 19 of text and the status row.
pub fn window_of_20_rows(
    settled: Settled,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));
    cx.run_until_parked();
    (window, cx)
}

/// The same with the movement on. Everything is at rest at first.
pub fn moving_window_of_20_rows(
    settled: Settled,
    cx: &mut TestAppContext,
) -> (Entity<DocumentWindow>, &mut VisualTestContext) {
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
    (window, cx)
}

/// The next frame of the display, `elapsed` later, if the window has asked for one. Says whether it has.
pub fn next_frame(elapsed: Duration, cx: &mut VisualTestContext) -> bool {
    cx.executor().advance_clock(elapsed);
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    asked > 0
}

/// Lets the frames of a display with 120 a second come until the window asks for no more, and says how many came.
/// More than 500 are a movement that never ends.
pub fn frames_until_it_rests(cx: &mut VisualTestContext) -> usize {
    (0..500)
        .find(|_| !next_frame(Duration::from_micros(8_333), cx))
        .expect("the movement comes to rest")
}

pub fn last_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Painted {
    window.read_with(cx, |window, _| {
        window
            .painted()
            .cloned()
            .expect("the window has painted a frame")
    })
}

pub fn last_key(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Option<KeyPress> {
    window.read_with(cx, |window, _| window.last_key().cloned())
}

pub fn text_of_the_last_row(painted: &Painted) -> String {
    text_of(painted.rows.last().expect("the status row was painted"))
}

pub fn text_of(row: &[PaintedRun]) -> String {
    row.iter().map(|run| run.text.as_str()).collect()
}

/// The text painted on row `row`; row 1 is the first line of the document.
pub fn row_painted(
    row: usize,
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
) -> String {
    text_of(&last_painted(window, cx).rows[row])
}

pub fn all_rows_painted(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> String {
    let rows = last_painted(window, cx).rows;
    let texts: Vec<String> = rows.iter().map(|row| text_of(row)).collect();
    texts.join("\n")
}

/// Whether two distances are the same, but for the rounding of adding up widths.
pub fn is_near(one: Pixels, other: Pixels) -> bool {
    (one - other).abs() < px(0.01)
}

/// The width of one ordinary character: that of the block cursor on the first one.
pub fn character_width(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> Pixels {
    cursor_painted(window, cx).width
}

pub fn cursor_painted(
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
) -> PaintedCursor {
    last_painted(window, cx).cursor.expect("a cursor to see")
}

/// The point `x` from where the text begins, half way down row `row`.
pub fn on_row(row: usize, x: Pixels) -> Point<Pixels> {
    point(MARGIN + x, LINE_HEIGHT * (row as f32 + 0.5))
}

pub fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, gpui::Modifiers::default());
}
