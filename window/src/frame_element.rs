#![cfg(target_os = "macos")]
//! The one element of the window: it paints the view's frame, one row per line height, with the
//! status row at the bottom, and passes the wheel, the keys, the pointer and what the system's input
//! method composes on to the window.

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    Pixels, ShapedLine, Size, Style, TextAlign, Window, fill, point, px, size,
};
use sorcerer_ide_view::frame::{CursorShape, Frame, Row};
use sorcerer_ide_view::to_review::Margin;

use crate::document_window::DocumentWindow;
use crate::listeners::{
    listen_to_the_input_method, listen_to_the_keys, listen_to_the_pointer, listen_to_the_wheel,
};
use crate::painted_rows::{PaintedRun, PlacedRow, Places, placed_rows};
use crate::shaped_rows::{
    LINE_HEIGHT, MARGIN, past_the_margin, rows_that_fit, shaped, shaped_open_text,
    width_of_a_space, x_of_column,
};
use crate::theme::Palette;

/// The width of a cursor drawn as a bar.
const BAR_WIDTH: Pixels = px(2.);

/// How thick a mark in the margin is.
const MARK_WIDTH: Pixels = px(3.);

/// What the element painted in its last frame, as plain values: the frame it was given, the color
/// behind it, what is selected, the cursor, and each row as it was painted, top first, the status
/// row last.
///
/// A window of 20 rows over version A of `fixed_clock.rs` paints 20 rows: the header, lines 1 to
/// 18, and the status `main  1 block`. With the list of keys open it paints the header, lines 1 to
/// 2, 16 rows of the list and the status. A window less than one row high paints none.
///
/// The list of keys has rows of its own, so it hides nothing of `selected` or `cursor`. The list to add from
/// has its rows in the same place, with the cursor in the line of its prompt on the status row.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub frame: Frame,
    pub background: Hsla,
    /// The band behind each header, over the whole width. That of the block with the cursor is stronger. A panel has the
    /// stronger one behind the row with its cursor, and no other.
    pub bands: Vec<PaintedTint>,
    /// The marks of the lines to review. They stand in the margin; every `x` here is counted from its right edge, where
    /// the text begins, but for those of `bands`.
    pub margin: Vec<PaintedMark>,
    /// The colors behind code. What is selected and the cursor are painted over them.
    pub tints: Vec<PaintedTint>,
    /// The color behind each match of what is looked for, and the stronger one of the match with the cursor. They
    /// are painted over `tints`, and what is selected goes over them.
    pub found: Vec<PaintedTint>,
    pub selected: Vec<PaintedSpan>,
    /// The cursor in the text, or while the prompt is open the one at the end of its line. With a
    /// composition open, or something typed by a begun sequence of keys, it is a bar at the end of that.
    pub cursor: Option<PaintedCursor>,
    /// `None` when none is open, or the cursor is off the rows shown.
    pub composition: Option<PaintedOpenText>,
    /// What a begun sequence of keys has typed, painted as a composition is: `j` with `j k` bound. It is
    /// apart from `composition`, as the system has not marked it and is told nothing of it.
    pub typed_so_far: Option<PaintedOpenText>,
    pub rows: Vec<Vec<PaintedRun>>,
}

impl Painted {
    /// What was painted at the cursor and is not in the text yet. It is one of the two at most.
    fn open_text(&self) -> Option<&PaintedOpenText> {
        self.composition.as_ref().or(self.typed_so_far.as_ref())
    }
}

/// The cursor as it was painted: its row from 0 at the top, how far it starts from the right edge of the
/// margin, how wide it is, and its shape. It is one row high.
///
/// A block is as wide as the character under it, and one space wide at a line's end. A bar is 2
/// pixels wide, and a block at least that.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedCursor {
    pub row: usize,
    pub x: Pixels,
    pub width: Pixels,
    pub shape: CursorShape,
}

/// A selected stretch of one row as it was painted: its row from 0 at the top, and how far from the
/// left edge of the text it starts and ends. It is one row high.
///
/// A selected line end is one space wide, so on a selected empty line the stretch goes from 0 to
/// the width of a space.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedSpan {
    pub row: usize,
    pub from_x: Pixels,
    pub to_x: Pixels,
}

/// A color behind a stretch of a row as it was painted, one row high: behind code, or the band of a header. In
/// flatwhite each keyword has one.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedTint {
    pub span: PaintedSpan,
    pub color: Hsla,
}

/// What was painted in the margin before one row, which says that a line is to review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintedMark {
    pub row: usize,
    pub margin: Margin,
}

/// Text that is not in the document yet as it was painted, underlined, over what stands after the cursor:
/// an open composition, or what a begun sequence of keys has typed. It has its row
/// from 0 at the top, how far it starts from where the text begins, how wide it is, and the text.
/// It is one row high.
///
/// With Option and `e` pressed at the start of line 1 it is a `´` on row 1 at 0, one character wide.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedOpenText {
    pub row: usize,
    pub x: Pixels,
    pub width: Pixels,
    pub text: String,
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

/// What prepainting worked out for paint: what is to be painted, the palette, which rows hold what,
/// each row shaped, in place, and shaped too what is open at the cursor.
pub struct Prepainted {
    painted: Painted,
    palette: Palette,
    places: Places,
    lines: Vec<PlacedLine>,
    /// Where the status row starts: see [`x_of_the_status_row`].
    status_row_x: Pixels,
    open_text_line: Option<ShapedLine>,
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
        let (frame, palette) = self.window.update(cx, |document, cx| {
            document.frame_of_rows(rows.saturating_sub(1), window, cx)
        });
        prepainted_of(frame, palette, rows, bounds.size.width, window)
    }

    /// Paints what is behind the rows, the rows and the open text, listens to the wheel, the keys, the
    /// pointer and the input method, and tells the window what it painted.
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
        let text = past_the_margin(bounds);
        paint_behind_the_rows(prepainted, bounds, window);
        paint_the_margin(prepainted, bounds, window);
        paint_lines(prepainted, text, window, cx);
        paint_the_open_text(prepainted, text, window, cx);
        listen_to_the_wheel(&self.window, bounds, window);
        listen_to_the_keys(&self.window, window);
        listen_to_the_pointer(&self.window, bounds, window);
        listen_to_the_input_method(&self.window, bounds, window, cx);
        let painted = prepainted.painted.clone();
        self.window
            .update(cx, |document, _| document.has_painted(painted));
    }
}

/// Everything `frame` needs to be painted in `palette` where `rows` rows fit.
fn prepainted_of(
    frame: Frame,
    palette: Palette,
    rows: usize,
    width: Pixels,
    window: &Window,
) -> Prepainted {
    let places = Places::of(&frame, rows);
    let placed = placed_rows(&frame, &palette, &places);
    let lines: Vec<PlacedLine> = placed
        .iter()
        .map(|placed| PlacedLine {
            row: placed.row,
            line: shaped(&placed.runs, window),
        })
        .collect();
    let space = width_of_a_space(window);
    let open_text_line = line_of_the_open_text(&frame, &palette, window);
    let room = width - MARGIN;
    let status_row_x = x_of_the_status_row(&frame, &lines, open_text_line.as_ref(), room);
    let cursor = painted_cursor(&frame, &places, &lines, space, status_row_x);
    let open_text = painted_open_text(cursor.as_ref(), open_text_line.as_ref());
    let cursor = open_text.as_ref().map(cursor_after).or(cursor);
    let (composition, typed_so_far) = match frame.composition {
        Some(_) => (open_text, None),
        None => (None, open_text),
    };
    Prepainted {
        painted: Painted {
            background: palette.background,
            bands: painted_bands(&frame, &lines[places.text.clone()], &palette, width),
            margin: painted_margin(&frame, &lines[places.text.clone()]),
            tints: painted_tints(&placed, &lines),
            found: painted_matches(&frame, &lines[places.text.clone()], &palette, space),
            selected: painted_spans(&frame, &lines[places.text.clone()], space),
            cursor,
            composition,
            typed_so_far,
            rows: placed.into_iter().map(|placed| placed.runs).collect(),
            frame,
        },
        palette,
        places,
        lines,
        status_row_x,
        open_text_line,
    }
}

fn line_of_the_open_text(frame: &Frame, palette: &Palette, window: &Window) -> Option<ShapedLine> {
    let color = palette.code.plain.letters;
    Some(shaped_open_text(open_text_of(frame)?, color, window))
}

/// What `frame` has at the cursor that is not in the text yet: the open composition, or else what a begun
/// sequence of keys has typed.
fn open_text_of(frame: &Frame) -> Option<&str> {
    let composed = frame.composition.as_ref().map(|open| open.text.as_str());
    composed.or(frame.typed_so_far.as_deref())
}

/// The open text goes where the cursor would be without it, and nowhere when that is not shown.
fn painted_open_text(
    cursor: Option<&PaintedCursor>,
    line: Option<&ShapedLine>,
) -> Option<PaintedOpenText> {
    let (cursor, line) = (cursor?, line?);
    Some(PaintedOpenText {
        row: cursor.row,
        x: cursor.x,
        width: line.width(),
        text: line.text.to_string(),
    })
}

/// The bar at the end of the open text, where its next letter goes.
fn cursor_after(open: &PaintedOpenText) -> PaintedCursor {
    PaintedCursor {
        row: open.row,
        x: open.x + open.width,
        width: BAR_WIDTH,
        shape: CursorShape::Bar,
    }
}

/// The band behind each header among `text`, the rows of the frame as they are placed: from the left edge to
/// `width`. Those that a list stands over are not among them, and have none. In a panel the row with its cursor has one.
fn painted_bands(
    frame: &Frame,
    text: &[PlacedLine],
    palette: &Palette,
    width: Pixels,
) -> Vec<PaintedTint> {
    let across = |placed: &PlacedLine, color| PaintedTint {
        color,
        span: PaintedSpan {
            row: placed.row,
            from_x: px(0.),
            to_x: width,
        },
    };
    let of_headers = text
        .iter()
        .zip(&frame.rows)
        .filter_map(|(placed, shown)| Some(across(placed, band_behind(shown, palette)?)));
    let with_the_cursor = row_with_the_panels_cursor(frame).and_then(|row| text.get(row));
    of_headers
        .chain(with_the_cursor.map(|placed| across(placed, palette.header_band_here)))
        .collect()
}

/// The panel's cursor is a row and not a character. Its title is on row 0.
fn row_with_the_panels_cursor(frame: &Frame) -> Option<usize> {
    Some(1 + frame.panel.as_ref()?.cursor?)
}

/// The color of the band behind `shown`, which only a header has.
fn band_behind(shown: &Row, palette: &Palette) -> Option<Hsla> {
    match shown {
        Row::Header {
            has_the_cursor: true,
            ..
        } => Some(palette.header_band_here),
        Row::Header { .. } => Some(palette.header_band),
        Row::Gap | Row::Line { .. } => None,
    }
}

/// What stands in the margin of each row of text, but for those with nothing there.
fn painted_margin(frame: &Frame, text: &[PlacedLine]) -> Vec<PaintedMark> {
    let mark_of = |(placed, shown): (&PlacedLine, &Row)| match shown {
        Row::Line { margin, .. } if *margin != Margin::Nothing => Some(PaintedMark {
            row: placed.row,
            margin: *margin,
        }),
        _ => None,
    };
    text.iter().zip(&frame.rows).filter_map(mark_of).collect()
}

/// Where the selected columns of each row of text go, measured on its shaped row in `text`.
fn painted_spans(frame: &Frame, text: &[PlacedLine], space: Pixels) -> Vec<PaintedSpan> {
    text.iter()
        .zip(&frame.rows)
        .flat_map(|(placed, shown)| {
            selected_columns(shown)
                .iter()
                .map(move |columns| span_of(columns, placed, space))
        })
        .collect()
}

/// Where the matches of each row of text go. The one with the cursor has the stronger color.
fn painted_matches(
    frame: &Frame,
    text: &[PlacedLine],
    palette: &Palette,
    space: Pixels,
) -> Vec<PaintedTint> {
    let matches_of_a_row = |(placed, shown): (&PlacedLine, &Row)| -> Vec<PaintedTint> {
        let Row::Line {
            found, found_here, ..
        } = shown
        else {
            return Vec::new();
        };
        let tint = |columns: &Range<usize>| PaintedTint {
            color: if found_here.as_ref() == Some(columns) {
                palette.found_here
            } else {
                palette.found
            },
            span: span_of(columns, placed, space),
        };
        found.iter().map(tint).collect()
    };
    text.iter()
        .zip(&frame.rows)
        .flat_map(matches_of_a_row)
        .collect()
}

/// Where `columns` of the row `placed` go.
fn span_of(columns: &Range<usize>, placed: &PlacedLine, space: Pixels) -> PaintedSpan {
    PaintedSpan {
        row: placed.row,
        from_x: x_of_column(&placed.line, columns.start, space),
        to_x: x_of_column(&placed.line, columns.end, space),
    }
}

/// Where the colors behind the runs of each row go. `lines` are the same rows, shaped.
fn painted_tints(placed: &[PlacedRow], lines: &[PlacedLine]) -> Vec<PaintedTint> {
    placed
        .iter()
        .zip(lines)
        .flat_map(|(placed, shaped)| tints_of_row(placed, &shaped.line))
        .collect()
}

/// The tints of one row, measured on its shaped `line`: with a color behind keywords alone, the row
/// `use std;` has one, from the start of the row to the end of `use`.
fn tints_of_row(placed: &PlacedRow, line: &ShapedLine) -> Vec<PaintedTint> {
    bytes_of_the_runs(&placed.runs)
        .zip(&placed.runs)
        .filter_map(|(bytes, run)| {
            Some(PaintedTint {
                color: run.behind?,
                span: PaintedSpan {
                    row: placed.row,
                    from_x: line.x_for_index(bytes.start),
                    to_x: line.x_for_index(bytes.end),
                },
            })
        })
        .collect()
}

/// The bytes of the row that each run takes: `use` and ` std` are `0..3` and `3..7`.
fn bytes_of_the_runs(runs: &[PaintedRun]) -> impl Iterator<Item = Range<usize>> {
    runs.iter().scan(0, |end, run| {
        let start = *end;
        *end += run.text.len();
        Some(start..*end)
    })
}

fn selected_columns(row: &Row) -> &[Range<usize>] {
    match row {
        Row::Gap | Row::Header { .. } => &[],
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
    status_row_x: Pixels,
) -> Option<PaintedCursor> {
    match frame.prompt {
        Some(_) => cursor_in_the_prompt(places, lines, status_row_x),
        None => cursor_in_the_text(frame, lines, space),
    }
}

/// A bar after the last character of the status row, which is the last of `lines`.
fn cursor_in_the_prompt(
    places: &Places,
    lines: &[PlacedLine],
    status_row_x: Pixels,
) -> Option<PaintedCursor> {
    Some(PaintedCursor {
        row: places.status?,
        x: status_row_x + lines.last()?.line.width(),
        width: BAR_WIDTH,
        shape: CursorShape::Bar,
    })
}

/// Where the status row starts, counted from where the text does: 0, but to the left of that where the line of the
/// prompt, with `open_text` and the cursor behind it, is longer than `room`. So the end of a long line is seen, which is
/// where a person types.
fn x_of_the_status_row(
    frame: &Frame,
    lines: &[PlacedLine],
    open_text: Option<&ShapedLine>,
    room: Pixels,
) -> Pixels {
    let line = lines.last().filter(|_| frame.prompt.is_some());
    line.map_or(px(0.), |placed| {
        let behind_it = open_text.map_or(px(0.), |open| open.width()) + BAR_WIDTH;
        (room - placed.line.width() - behind_it).min(px(0.))
    })
}

/// Where the frame's cursor goes, measured on its shaped row, so that a wide character before it
/// or under it does not throw it off. `None` when the frame has none.
///
/// A block is never narrower than a bar. The next character can start where this one does, within
/// an emoji made of several, or to the left of it, in text that runs from right to left.
fn cursor_in_the_text(frame: &Frame, lines: &[PlacedLine], space: Pixels) -> Option<PaintedCursor> {
    let cursor = frame.cursor?;
    let line = &lines[cursor.row].line;
    let x = x_of_column(line, cursor.column, space);
    let next_x = x_of_column(line, cursor.column + 1, space);
    Some(PaintedCursor {
        row: cursor.row,
        x,
        width: match cursor.shape {
            CursorShape::Bar => BAR_WIDTH,
            CursorShape::Block => (next_x - x).max(BAR_WIDTH),
        },
        shape: cursor.shape,
    })
}

/// Paints the background, then the bands of the headers and the colors behind code, then what is selected,
/// then the cursor, then the ground of the list of keys or of the list to add from. All of it goes before
/// the rows, so that every character is read on top.
fn paint_behind_the_rows(prepainted: &Prepainted, bounds: Bounds<Pixels>, window: &mut Window) {
    let Prepainted {
        painted,
        palette,
        places,
        ..
    } = prepainted;
    let text = past_the_margin(bounds);
    window.paint_quad(fill(bounds, painted.background));
    for band in &painted.bands {
        window.paint_quad(fill(covered_by(&band.span, bounds), band.color));
    }
    for stretch in painted.tints.iter().chain(&painted.found) {
        window.paint_quad(fill(covered_by(&stretch.span, text), stretch.color));
    }
    for span in &painted.selected {
        window.paint_quad(fill(covered_by(span, text), palette.selection));
    }
    if let Some(cursor) = &painted.cursor {
        let covered = on_row(cursor.row, cursor.x, cursor.width, text);
        window.paint_quad(fill(covered, palette.cursor(cursor.shape)));
    }
    for row in places.keys.clone().chain(places.choices.clone()) {
        let covered = on_row(row, px(0.), bounds.size.width, bounds);
        window.paint_quad(fill(covered, palette.key_list));
    }
}

/// Paints in the margin which lines are to review: a bar as high as the row before each line that an agent wrote, and
/// a short stroke at the top of the row below lines that were only taken out, or at the bottom of the row above them.
fn paint_the_margin(prepainted: &Prepainted, bounds: Bounds<Pixels>, window: &mut Window) {
    let bar = size(MARK_WIDTH, LINE_HEIGHT);
    let stroke = size(MARGIN - px(2.), MARK_WIDTH);
    for mark in &prepainted.painted.margin {
        let (down, covered) = match mark.margin {
            Margin::Nothing => continue,
            Margin::ToReview => (px(0.), bar),
            Margin::TakenOutAbove => (px(0.), stroke),
            Margin::TakenOutBelow => (LINE_HEIGHT - MARK_WIDTH, stroke),
        };
        let row = on_row(mark.row, px(0.), MARGIN, bounds);
        let covered = Bounds::new(row.origin + point(px(0.), down), covered);
        window.paint_quad(fill(covered, prepainted.palette.to_review));
    }
}

fn covered_by(span: &PaintedSpan, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    on_row(span.row, span.from_x, span.to_x - span.from_x, bounds)
}

/// The part of row `row` from `x` on, `width` wide, in an element at `bounds`.
pub(crate) fn on_row(
    row: usize,
    x: Pixels,
    width: Pixels,
    bounds: Bounds<Pixels>,
) -> Bounds<Pixels> {
    let origin = point(
        bounds.origin.x + x,
        bounds.origin.y + LINE_HEIGHT * row as f32,
    );
    Bounds::new(origin, size(width, LINE_HEIGHT))
}

/// Paints the open text over the text after the cursor. That is hidden and not moved, as the
/// open text is not in the document yet.
fn paint_the_open_text(
    prepainted: &Prepainted,
    text: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if let (Some(open), Some(line)) = (prepainted.painted.open_text(), &prepainted.open_text_line) {
        let covered = on_row(open.row, open.x, open.width, text);
        window.paint_quad(fill(covered, prepainted.painted.background));
        paint_line(line, open.row, covered, window, cx);
    }
}

fn paint_lines(prepainted: &Prepainted, text: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    for placed in &prepainted.lines {
        let is_the_status_row = Some(placed.row) == prepainted.places.status;
        let x = if is_the_status_row {
            prepainted.status_row_x
        } else {
            px(0.)
        };
        let covered = on_row(placed.row, x, text.size.width, text);
        paint_line(&placed.line, placed.row, covered, window, cx);
    }
}

/// Paints `line`, which goes on row `row`, from the left edge of `covered` on.
fn paint_line(
    line: &ShapedLine,
    row: usize,
    covered: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let painted = line.paint(
        covered.origin,
        LINE_HEIGHT,
        TextAlign::Left,
        None,
        window,
        cx,
    );
    if let Err(error) = painted {
        log::warn!("{}", unpainted_row_text(row, &error));
    }
}

fn unpainted_row_text(row: usize, error: &dyn std::fmt::Display) -> String {
    format!("row {row} was not painted: {error}")
}
