#![cfg(target_os = "macos")]
//! The one element of the window: it paints the view's frame, one row per line height, with the
//! status row at the bottom, and passes the wheel, the keys and the pointer on to the window.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    Pixels, Point, ShapedLine, Size, Style, TextAlign, Window, fill, point, px, size,
};
use sorcerer_ide_view::frame::{CursorShape, Frame, Row};

use crate::document_window::DocumentWindow;
use crate::listeners::{listen_to_the_keys, listen_to_the_pointer, listen_to_the_wheel};
use crate::painted_rows::{Places, placed_rows};
use crate::shaped_rows::{ShownText, shaped, width_of_a_space, x_of_column};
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
/// behind it, what is selected, the cursor, and each row as it was painted, top first, the status
/// row last.
///
/// A window of 20 rows over version A of `fixed_clock.rs` paints 20 rows: the header, lines 1 to
/// 18, and the status `main  1 block`. With the list of keys open it paints the header, lines 1 to
/// 6, 12 rows of the list and the status. A window less than one row high paints none.
///
/// What the list of keys covers is not painted: `selected` and `cursor` leave it out too.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub frame: Frame,
    pub background: Hsla,
    pub selected: Vec<PaintedSpan>,
    /// The cursor in the text, or while the prompt is open the one at the end of its line.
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

/// A selected stretch of one row as it was painted: its row from 0 at the top, and how far from the
/// element's left edge it starts and ends. It is one row high.
///
/// A selected line end is one space wide, so on a selected empty line the stretch goes from 0 to
/// the width of a space.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedSpan {
    pub row: usize,
    pub from_x: Pixels,
    pub to_x: Pixels,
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

/// What prepainting worked out for paint: what is to be painted, the theme, which rows hold what,
/// each row shaped, in place, and the rows of text among them for the pointer.
pub struct Prepainted {
    painted: Painted,
    theme: Theme,
    places: Places,
    lines: Vec<PlacedLine>,
    text: Rc<ShownText>,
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
        let (frame, theme) = self.window.update(cx, |document, cx| {
            document.frame_of_rows(rows.saturating_sub(1), window, cx)
        });
        prepainted_of(frame, theme, rows, bounds.origin, window)
    }

    /// Paints what is behind the rows and then the rows, listens to the wheel, the keys and the
    /// pointer, and tells the window what it painted.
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
        paint_behind_the_rows(prepainted, bounds, window);
        paint_lines(&prepainted.lines, bounds, window, cx);
        listen_to_the_wheel(&self.window, bounds, window);
        listen_to_the_keys(&self.window, window);
        listen_to_the_pointer(&self.window, &prepainted.text, window);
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

/// Everything `frame` needs to be painted in `theme` where `rows` rows fit below `origin`.
fn prepainted_of(
    frame: Frame,
    theme: Theme,
    rows: usize,
    origin: Point<Pixels>,
    window: &Window,
) -> Prepainted {
    let places = Places::of(&frame, rows);
    let placed = placed_rows(&frame, theme, &places);
    let lines: Vec<PlacedLine> = placed
        .iter()
        .map(|placed| PlacedLine {
            row: placed.row,
            line: shaped(&placed.runs, window),
        })
        .collect();
    let text = shown_text(&lines, &places, origin);
    let space = width_of_a_space(window);
    Prepainted {
        painted: Painted {
            background: theme.background(),
            selected: painted_spans(&frame, &text.lines, space),
            cursor: painted_cursor(&frame, &places, &lines, space),
            rows: placed.into_iter().map(|placed| placed.runs).collect(),
            frame,
        },
        theme,
        places,
        lines,
        text: Rc::new(text),
    }
}

/// The rows of text among `lines`, which come first.
fn shown_text(lines: &[PlacedLine], places: &Places, origin: Point<Pixels>) -> ShownText {
    ShownText {
        origin,
        lines: lines[places.text.clone()]
            .iter()
            .map(|placed| placed.line.clone())
            .collect(),
        room: places.keys.start,
    }
}

/// Where the selected columns of each row of text go, measured on its shaped row in `text`.
fn painted_spans(frame: &Frame, text: &[ShapedLine], space: Pixels) -> Vec<PaintedSpan> {
    text.iter()
        .zip(&frame.rows)
        .enumerate()
        .flat_map(|(row, (line, shown))| {
            selected_columns(shown)
                .iter()
                .map(move |columns| PaintedSpan {
                    row,
                    from_x: x_of_column(line, columns.start, space),
                    to_x: x_of_column(line, columns.end, space),
                })
        })
        .collect()
}

fn selected_columns(row: &Row) -> &[Range<usize>] {
    match row {
        Row::Header { .. } => &[],
        Row::Line { selected, .. } => selected,
    }
}

/// The one cursor to paint: while the prompt is open the one at the end of its line, and else the
/// one in the text.
fn painted_cursor(
    frame: &Frame,
    places: &Places,
    lines: &[PlacedLine],
    space: Pixels,
) -> Option<PaintedCursor> {
    match frame.prompt {
        Some(_) => cursor_in_the_prompt(places, lines),
        None => cursor_in_the_text(frame, places, lines, space),
    }
}

/// A bar after the last character of the status row, which is the last of `lines`.
fn cursor_in_the_prompt(places: &Places, lines: &[PlacedLine]) -> Option<PaintedCursor> {
    Some(PaintedCursor {
        row: places.status?,
        x: lines.last()?.line.width(),
        width: BAR_WIDTH,
        shape: CursorShape::Bar,
    })
}

/// Where the frame's cursor goes, measured on its shaped row, so that a wide character before it
/// or under it does not throw it off. `None` when the list of keys covers its row.
fn cursor_in_the_text(
    frame: &Frame,
    places: &Places,
    lines: &[PlacedLine],
    space: Pixels,
) -> Option<PaintedCursor> {
    let cursor = frame
        .cursor
        .filter(|cursor| places.text.contains(&cursor.row))?;
    let line = &lines[cursor.row].line;
    let x = x_of_column(line, cursor.column, space);
    Some(PaintedCursor {
        row: cursor.row,
        x,
        width: match cursor.shape {
            CursorShape::Bar => BAR_WIDTH,
            CursorShape::Block => x_of_column(line, cursor.column + 1, space) - x,
        },
        shape: cursor.shape,
    })
}

/// Paints the background, then what is selected, then the cursor, then the ground of the list of
/// keys. All of it goes before the rows, so that every character is read on top.
fn paint_behind_the_rows(prepainted: &Prepainted, bounds: Bounds<Pixels>, window: &mut Window) {
    let Prepainted {
        painted,
        theme,
        places,
        ..
    } = prepainted;
    window.paint_quad(fill(bounds, painted.background));
    for span in &painted.selected {
        let covered = on_row(span.row, span.from_x, span.to_x - span.from_x, bounds);
        window.paint_quad(fill(covered, theme.selection()));
    }
    if let Some(cursor) = &painted.cursor {
        let covered = on_row(cursor.row, cursor.x, cursor.width, bounds);
        window.paint_quad(fill(covered, theme.cursor(cursor.shape)));
    }
    for row in places.keys.clone() {
        let covered = on_row(row, px(0.), bounds.size.width, bounds);
        window.paint_quad(fill(covered, theme.key_list()));
    }
}

/// The part of row `row` from `x` on, `width` wide, in an element at `bounds`.
fn on_row(row: usize, x: Pixels, width: Pixels, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let origin = point(
        bounds.origin.x + x,
        bounds.origin.y + LINE_HEIGHT * row as f32,
    );
    Bounds::new(origin, size(width, LINE_HEIGHT))
}

fn paint_lines(lines: &[PlacedLine], bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    for placed in lines {
        let origin = on_row(placed.row, px(0.), bounds.size.width, bounds).origin;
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
