#![cfg(target_os = "macos")]
//! The one element of the window: it paints the view's frame, one row per line height, with the
//! status row at the bottom, and passes the wheel and the keys on to the window.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla,
    InspectorElementId, KeyDownEvent, LayoutId, Pixels, ScrollEvent, ShapedLine, Size, Style,
    TextAlign, TextRun, Window, fill, font, point, px, size,
};
use sorcerer_ide_view::frame::{CursorShape, Frame, Row};

use crate::document_window::DocumentWindow;
use crate::theme::Theme;

/// The font the text is painted in, at [`FONT_SIZE`].
pub const FONT_FAMILY: &str = "Menlo";

/// The size of the text: 13 pixels.
pub const FONT_SIZE: Pixels = px(13.);

/// The height of one row: 20 pixels, so a window 400 pixels high holds 20 rows, 19 of text and the
/// status row.
pub const LINE_HEIGHT: Pixels = px(20.);

/// The width of a cursor drawn as a bar.
const BAR_WIDTH: Pixels = px(2.);

/// What the element painted in its last frame, as plain values: the frame it was given, the colour
/// behind it, the cursor, and each row as it was painted, top first, the status row last.
///
/// A window of 20 rows over version A of `fixed_clock.rs` paints 20 rows: the header, lines 1 to
/// 18, and the status `main  1 block`. A window less than one row high paints none.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub frame: Frame,
    pub background: Hsla,
    pub cursor: Option<PaintedCursor>,
    pub rows: Vec<Vec<PaintedRun>>,
}

/// The cursor as it was painted: its row from 0 at the top, how far it starts from the element's
/// left edge, how wide it is, and its shape. It is one row high.
///
/// A block is as wide as the character under it, and one space wide at a line's end. A bar is 2
/// pixels wide.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedCursor {
    pub row: usize,
    pub x: Pixels,
    pub width: Pixels,
    pub shape: CursorShape,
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

/// What prepainting worked out for paint: what is to be painted, the colour of the cursor, and each
/// row shaped, in place.
pub struct Prepainted {
    painted: Painted,
    cursor_colour: Hsla,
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

    /// Holds the focus, works out the rows from the element's height, tells the window, and shapes
    /// what it gives.
    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepainted {
        let focus = self.window.read(cx).focus_handle().clone();
        window.set_focus_handle(&focus, cx);
        let rows = rows_that_fit(bounds.size.height);
        let (frame, theme) = self.window.update(cx, |document, _| {
            document.frame_of_rows(rows.saturating_sub(1))
        });
        prepainted_of(frame, theme, rows, window)
    }

    /// Paints the background, the cursor and the rows, listens to the wheel and the keys, and tells
    /// the window what it painted.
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
        if let Some(cursor) = &prepainted.painted.cursor {
            paint_cursor(cursor, prepainted.cursor_colour, bounds, window);
        }
        paint_lines(&prepainted.lines, bounds, window, cx);
        listen_to_the_wheel(&self.window, bounds, window);
        listen_to_the_keys(&self.window, window);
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

/// Everything `frame` needs to be painted in `theme` where `rows` rows fit.
fn prepainted_of(frame: Frame, theme: Theme, rows: usize, window: &Window) -> Prepainted {
    let painted_rows = painted_rows(&frame, theme, rows);
    let lines = placed_lines(&painted_rows, frame.rows.len(), rows, window);
    let cursor = painted_cursor(&frame, &lines, window);
    Prepainted {
        painted: Painted {
            frame,
            background: theme.background(),
            cursor,
            rows: painted_rows,
        },
        cursor_colour: theme.cursor(),
        lines,
    }
}

/// The rows to paint, in `theme`'s colours: the frame's rows, then the status row, which goes only
/// where there is a row for it.
fn painted_rows(frame: &Frame, theme: Theme, rows: usize) -> Vec<Vec<PaintedRun>> {
    let status = (rows > 0).then(|| vec![run(&frame.status, theme.status())]);
    frame
        .rows
        .iter()
        .map(|row| painted_row(row, theme))
        .chain(status)
        .collect()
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
fn placed_lines(
    painted_rows: &[Vec<PaintedRun>],
    frame_rows: usize,
    rows: usize,
    window: &Window,
) -> Vec<PlacedLine> {
    painted_rows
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

/// Where the frame's cursor goes, measured on its shaped row, so that a wide character before it
/// or under it does not throw it off.
fn painted_cursor(frame: &Frame, lines: &[PlacedLine], window: &Window) -> Option<PaintedCursor> {
    let cursor = frame.cursor?;
    let line = &lines.get(cursor.row)?.line;
    let x = x_of_column(line, cursor.column);
    Some(PaintedCursor {
        row: cursor.row,
        x,
        width: match cursor.shape {
            CursorShape::Bar => BAR_WIDTH,
            CursorShape::Block if cursor.column < line.text.chars().count() => {
                x_of_column(line, cursor.column + 1) - x
            }
            CursorShape::Block => width_of_a_space(window),
        },
        shape: cursor.shape,
    })
}

/// How far from the start of `line` the character at `column` is drawn, or the line's end when it
/// has no such column. The line's tabs are already spaces, so each character is one column.
fn x_of_column(line: &ShapedLine, column: usize) -> Pixels {
    let byte = line
        .text
        .char_indices()
        .nth(column)
        .map_or(line.text.len(), |(at, _)| at);
    line.x_for_index(byte)
}

fn width_of_a_space(window: &Window) -> Pixels {
    let space = shaped(&[run(" ", Hsla::default())], window);
    x_of_column(&space, 1)
}

/// Paints the cursor. It goes before the rows, so that the character it covers is read on top.
fn paint_cursor(cursor: &PaintedCursor, colour: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let origin = point(
        bounds.origin.x + cursor.x,
        bounds.origin.y + LINE_HEIGHT * cursor.row as f32,
    );
    let covered = Bounds::new(origin, size(cursor.width, LINE_HEIGHT));
    window.paint_quad(fill(covered, colour));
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

/// Passes each key pressed while the element holds the focus to the window, once, as it bubbles
/// up. The key is left to go on to the system, so `cmd-q` and the like still work.
fn listen_to_the_keys(document: &Entity<DocumentWindow>, window: &mut Window) {
    let document = document.clone();
    window.on_key_event(move |event: &KeyDownEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            document.update(cx, |document, cx| {
                document.key_pressed(&event.keystroke, cx)
            });
        }
    });
}
