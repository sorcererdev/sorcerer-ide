#![cfg(target_os = "macos")]
//! The one element of the window: it paints the view's frame, one row per line height, with the
//! status row at the bottom, and passes the wheel on to the window.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, ScrollEvent, ShapedLine, Size, Style, TextAlign, TextRun,
    Window, fill, font, point, px,
};
use sorcerer_ide_view::frame::{Frame, Row};

use crate::document_window::DocumentWindow;
use crate::theme::Theme;

/// The font the text is painted in, at [`FONT_SIZE`].
pub const FONT_FAMILY: &str = "Menlo";

/// The size of the text: 13 pixels.
pub const FONT_SIZE: Pixels = px(13.);

/// The height of one row: 20 pixels, so a window 400 pixels high holds 20 rows, 19 of text and the
/// status row.
pub const LINE_HEIGHT: Pixels = px(20.);

/// What the element painted in its last frame, as plain values: the frame it was given, the colour
/// behind it, and each row as it was painted, top first, the status row last.
///
/// A window of 20 rows over version A of `fixed_clock.rs` paints 20 rows: the header, lines 1 to
/// 18, and the status `main  1 block`. A window less than one row high paints none.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub frame: Frame,
    pub background: Hsla,
    pub rows: Vec<Vec<PaintedRun>>,
}

/// A stretch of one painted row, and the colour it was painted in.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedRun {
    pub text: String,
    pub colour: Hsla,
}

/// The element that paints the frame of `window`'s view, and nothing else. It fills the window.
pub struct FrameElement {
    window: Entity<DocumentWindow>,
}

impl FrameElement {
    pub fn new(window: Entity<DocumentWindow>) -> FrameElement {
        FrameElement { window }
    }
}

/// What prepainting worked out for paint: what is to be painted, and each row shaped, in place.
pub struct Prepainted {
    painted: Painted,
    lines: Vec<PlacedLine>,
}

/// A shaped row and the number of the row it is painted on, from 0 at the top.
struct PlacedLine {
    row: usize,
    line: ShapedLine,
}

impl Element for FrameElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: Size::full(),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    /// Works out the rows from the element's height, tells the window, and shapes what it gives.
    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepainted {
        let rows = rows_that_fit(bounds.size.height);
        let (frame, theme) = self.window.update(cx, |document, _| {
            document.frame_of_rows(rows.saturating_sub(1))
        });
        let painted = painted_of(frame, theme, rows);
        let lines = placed_lines(&painted, rows, window);
        Prepainted { painted, lines }
    }

    /// Paints the background and the rows, listens to the wheel, and tells the window what it
    /// painted.
    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        prepainted: &mut Prepainted,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.paint_quad(fill(bounds, prepainted.painted.background));
        paint_lines(&prepainted.lines, bounds, window, cx);
        listen_to_the_wheel(&self.window, bounds, window);
        let painted = prepainted.painted.clone();
        self.window
            .update(cx, |document, _| document.has_painted(painted));
    }
}

/// The whole rows a height holds, the status row among them: 400 pixels hold 20, and 19 pixels
/// none.
fn rows_that_fit(height: Pixels) -> usize {
    (height / LINE_HEIGHT).floor().max(0.) as usize
}

/// The rows to paint, in `theme`'s colours: the frame's rows, then the status row, which goes only
/// where there is a row for it.
fn painted_of(frame: Frame, theme: Theme, rows: usize) -> Painted {
    let status = (rows > 0).then(|| vec![run(&frame.status, theme.status())]);
    let painted_rows = frame
        .rows
        .iter()
        .map(|row| painted_row(row, theme))
        .chain(status)
        .collect();
    Painted {
        frame,
        background: theme.background(),
        rows: painted_rows,
    }
}

fn painted_row(row: &Row, theme: Theme) -> Vec<PaintedRun> {
    match row {
        Row::Header { text } => vec![run(text, theme.header())],
        Row::Line { runs, .. } => runs
            .iter()
            .map(|shown| run(&shown.text, theme.colour(shown.colour)))
            .collect(),
    }
}

fn run(text: &str, colour: Hsla) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        colour,
    }
}

/// Each painted row shaped, on its row: the frame's rows from the top, the status row on the last
/// row of the `rows` that fit.
fn placed_lines(painted: &Painted, rows: usize, window: &Window) -> Vec<PlacedLine> {
    let frame_rows = painted.frame.rows.len();
    painted
        .rows
        .iter()
        .enumerate()
        .map(|(index, runs)| PlacedLine {
            row: if index < frame_rows { index } else { rows - 1 },
            line: shaped(runs, window),
        })
        .collect()
}

/// One row shaped in the window's font. A run's length is its text's length in bytes.
fn shaped(runs: &[PaintedRun], window: &Window) -> ShapedLine {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let text_runs: Vec<TextRun> = runs
        .iter()
        .map(|run| TextRun {
            len: run.text.len(),
            font: font(FONT_FAMILY),
            color: run.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        })
        .collect();
    window
        .text_system()
        .shape_line(text.into(), FONT_SIZE, &text_runs, None)
}

fn paint_lines(lines: &[PlacedLine], bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    for placed in lines {
        let origin = point(
            bounds.origin.x,
            bounds.origin.y + LINE_HEIGHT * placed.row as f32,
        );
        if let Err(error) =
            placed
                .line
                .paint(origin, LINE_HEIGHT, TextAlign::Left, None, window, cx)
        {
            log::warn!("{}", unpainted_row_text(placed.row, &error));
        }
    }
}

fn unpainted_row_text(row: usize, error: &dyn std::fmt::Display) -> String {
    format!("row {row} was not painted: {error}")
}

/// Passes each turn of the wheel over the element to the window, once, as it bubbles up.
fn listen_to_the_wheel(
    document: &Entity<DocumentWindow>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let document = document.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && bounds.contains(&event.position) {
            document.update(cx, |document, cx| document.wheel_turned(event.delta, cx));
        }
    });
}
