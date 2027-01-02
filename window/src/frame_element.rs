#![cfg(target_os = "macos")]
//! The one element of the window: it paints the view's frame, one row per line height, with the
//! status row at the bottom, and passes the wheel, the keys, the pointer and what the system's input
//! method composes on to the window.

use std::ops::Range;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Element, ElementId, Entity, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, PathBuilder, Pixels, Point, ShapedLine, Size, Style, TextAlign,
    Window, fill, outline, point, px, size,
};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::{CursorShape, Frame, Row};
use sorcerer_ide_view::to_review::Margin;

use crate::document_window::DocumentWindow;

use crate::glowing::{GlowFading, light_at, moment_of_the_movement, paint_the_light};
use crate::kept_rows::{DrawnRow, RowAt, RowBeside, SlidingRows, Stretch};
use crate::lines_pushed::{LinesOfAPush, PaintedPush};
use crate::listeners::{
    listen_to_the_input_method, listen_to_the_keys, listen_to_the_pointer, listen_to_the_wheel,
};
use crate::moving::{CursorHome, CursorIsOn, Homes, Moving};
use crate::painted_rows::{
    PaintedRun, PlacedRow, Places, marks_of_the_side, placed_rows, rows_of_the_side, star_run,
};
use crate::pane_motion::AgentsChange;
use crate::shaped_rows::{
    LINE_BETWEEN, LINE_HEIGHT, MARGIN, beside_the_side, columns_that_fit, parts_of_the_panes,
    past_the_margin, rows_that_fit, shaped, shaped_open_text, width_of_a_space, width_of_the_side,
    x_of_column,
};
use crate::start_page::left_of_the_page;
use crate::theme::Palette;

/// The width of a cursor drawn as a bar.
const BAR_WIDTH: Pixels = px(2.);

/// The width of the edge of a cursor that is hollow.
const EDGE_OF_A_HOLLOW_CURSOR: Pixels = px(1.);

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
    /// The band behind each header, over all the width there is for the text. That of the block with the cursor is stronger. A
    /// panel has the stronger one behind the row with its cursor, and no other.
    pub bands: Vec<PaintedTint>,
    /// Where the headers of what agents work at are. Their bands are among `bands`, in a color of their own.
    pub at_work: Vec<PaintedSpan>,
    /// The part of each of these headers that the light is over, which can be beside it. `None` where there is no such header,
    /// while the window is not in front, and with the movement off.
    pub light: Option<Range<Pixels>>,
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
    /// The four corners of a cursor that is still on its way to there, from the top left one round with the clock,
    /// counted from where the text begins. `None` when it is in its place, on its row as that was painted.
    pub cursor_corners: Option<[Point<Pixels>; 4]>,
    /// `None` when none is open, or the cursor is off the rows shown.
    pub composition: Option<PaintedOpenText>,
    /// What a begun sequence of keys has typed, painted as a composition is: `j` with `j k` bound. It is
    /// apart from `composition`, as the system has not marked it and is told nothing of it.
    pub typed_so_far: Option<PaintedOpenText>,
    pub rows: Vec<Vec<PaintedRun>>,
    /// The lines that are on their way out of their rows, pushed by the ones that are in `rows`.
    pub pushed: Vec<PaintedPush>,
    /// The star left of the status row, while an answer of the core takes long.
    pub star_in_the_margin: Option<PaintedRun>,
    /// The tree of the files beside the text, while it is open. The text and what is drawn with it have the width that
    /// it leaves.
    pub side: Option<PaintedSide>,
    /// How far from where the text begins every line of the start page starts. `None` while there is no such page.
    pub start_page_x: Option<Pixels>,
    /// How far below its place the text was painted, while it slides there. It is 0 at rest. Every `row` here counts as
    /// if it were. The first row and those of a list or a panel are always in their places.
    pub text_away: Pixels,
    /// The rows painted beside those of the frame, top first: they are still in sight, or so near that one more pixel
    /// shows them. At rest there are none.
    pub rows_beside: Vec<RowBeside>,
}

impl Painted {
    /// What was painted at the cursor and is not in the text yet. It is one of the two at most.
    fn open_text(&self) -> Option<&PaintedOpenText> {
        self.composition.as_ref().or(self.typed_so_far.as_ref())
    }

    /// The color of the band behind row `row`.
    fn band_on(&self, row: usize) -> Option<Hsla> {
        let band = self.bands.iter().find(|band| band.span.row == row)?;
        Some(band.color)
    }

    fn is_at_work_on(&self, row: usize) -> bool {
        self.at_work.iter().any(|header| header.row == row)
    }

    /// The line of row `row` and the one that it pushes out, both shaped, where there is one: that fades, and the other
    /// comes.
    fn push_on(&self, row: usize, window: &Window) -> Option<LinesOfAPush> {
        let PaintedPush { text, gone, .. } = self.pushed.iter().find(|push| push.row == row)?;
        let comes = self.rows.get(row)?.first()?;
        let faint = |text: &str, seen| PaintedRun {
            text: text.to_string(),
            color: comes.color.opacity(seen),
            behind: None,
        };
        Some(LinesOfAPush {
            goes: shaped(&[faint(text, 1. - gone)], window),
            comes: shaped(&[faint(&comes.text, *gone)], window),
            gone: *gone,
        })
    }

    /// The colors behind the text of row `row`, those on top last. What is selected has the color `selection`.
    fn stretches_on(&self, row: usize, selection: Hsla) -> Vec<Stretch> {
        let tints = self.tints.iter().chain(&self.found);
        let selected = self.selected.iter().map(|span| (span, selection));
        tints
            .map(|tint| (&tint.span, tint.color))
            .chain(selected)
            .filter(|(span, _)| span.row == row)
            .map(|(span, color)| Stretch {
                across: span.from_x..span.to_x,
                color,
            })
            .collect()
    }

    fn margin_of(&self, row: usize) -> Margin {
        let mark = self.margin.iter().find(|mark| mark.row == row);
        mark.map_or(Margin::Nothing, |mark| mark.margin)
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

/// The tree of the files as it was painted, at the left edge of the window. The text begins past it and the margin.
///
/// In a window of 101 columns it is 32 of them wide, which are 251 pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedSide {
    pub width: Pixels,
    /// Top first, from row 0 on. It is never on its way to somewhere.
    pub rows: Vec<PaintedRun>,
    /// Each in the column before the last of the tree, whatever its row's text takes.
    pub marks: Vec<PaintedSideMark>,
    /// Behind the row with its cursor, counted from the left edge of the window.
    pub band: Option<PaintedTint>,
}

/// The `●` or `◦` of row `row` of the tree, `x` from the left edge of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedSideMark {
    pub row: usize,
    pub x: Pixels,
    pub run: PaintedRun,
}

/// The element that paints the frame of each pane of `window`, and nothing else. It fills the window.
pub struct FrameElement {
    window: Entity<DocumentWindow>,
}

impl FrameElement {
    pub fn new(window: Entity<DocumentWindow>) -> FrameElement {
        FrameElement { window }
    }

    fn prepaint_the_pane(
        &self,
        pane: Buffer,
        rows: usize,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut App,
    ) -> PaneToPaint {
        let (frame, palette) = self.window.read(cx).frame_now(pane);
        let width = bounds.size.width;
        let change = self.agents_go_on(pane, &frame, rows, width, window, cx);
        let an_agents_change_goes_on = !change.is_at_rest();
        let mut still = still_frame_of(frame, palette, rows, width, change, window);
        still.painted.light = self.light_over(&still.painted.at_work, window, cx);
        PaneToPaint {
            pane,
            bounds,
            prepainted: on_its_way(still, pane, &self.window, window, cx),
            an_agents_change_goes_on,
        }
    }

    /// What is on its way of what `pane` shows of its agents, now that it shows `frame`, where `rows` rows fit and each is
    /// `width` wide. An open list hides rows, and so what is on these.
    fn agents_go_on(
        &self,
        pane: Buffer,
        frame: &Frame,
        rows: usize,
        width: Pixels,
        window: &Window,
        cx: &mut App,
    ) -> AgentsChange {
        let in_sight = Places::of(frame, rows).text.end.min(frame.rows.len());
        let width = width - width_of_the_side(frame, width_of_a_space(window));
        let now = moment_of_the_movement(window, cx);
        self.window.update(cx, |document, _| {
            let motion = document.motion_mut(pane);
            motion.agents_go_on(&frame.rows[..in_sight], width, now)
        })
    }

    /// The part of each of the headers `at_work` that the light is over now.
    fn light_over(
        &self,
        at_work: &[PaintedSpan],
        window: &Window,
        cx: &mut App,
    ) -> Option<Range<Pixels>> {
        let width = at_work.first()?.to_x;
        let since_it_began = self
            .window
            .update(cx, |document, cx| document.light_goes_on(window, cx))?;
        Some(light_at(since_it_began, width))
    }

    /// Listens to what the pointer and the wheel do in `pane`, and in the one with the keys to the input method.
    fn listen_in(&self, pane: &PaneToPaint, window: &mut Window, cx: &mut App) {
        listen_to_the_wheel(&self.window, pane.pane, pane.bounds, window);
        listen_to_the_pointer(&self.window, pane.pane, pane.bounds, window);
        if pane.has_the_keys() {
            listen_to_the_input_method(&self.window, pane.bounds, window, cx);
        }
    }
}

/// What prepainting worked out for one pane: what is to be painted, the palette, which rows hold what,
/// how far on its way each thing is, each row shaped, and shaped too what is open at the cursor.
pub struct Prepainted {
    painted: Painted,
    palette: Palette,
    places: Places,
    moving: Moving,
    /// The rows of text below the first one, and those beside them that are still in sight.
    sliding: Vec<RowAt>,
    /// The other rows above an open list and the status row: the first one of the text, or those of a panel or of the
    /// start page.
    in_place: Vec<RowAt>,
    /// The rows of an open list and the status row. They have the whole width, also beside an open tree.
    below: Vec<RowAt>,
    /// The texts and the marks of the tree beside the text.
    side_lines: Vec<SideLine>,
    open_text_line: Option<ShapedLine>,
}

impl Prepainted {
    /// The part of an element at `bounds` for the text and what is drawn with it, past the tree beside it.
    ///
    /// The cursor and the open text do not ask for it. While the tree is open they can only be in the prompt, which is on
    /// the status row, and else this is all of `bounds`.
    fn part_of_the_text(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        beside_the_side(bounds, self.width_of_the_side())
    }

    /// The part of the tree beside the text, down to an open list or the status row.
    fn part_of_the_side(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let height = top_of(self.places.rows_for_the_text());
        Bounds::new(bounds.origin, size(self.width_of_the_side(), height))
    }

    fn width_of_the_side(&self) -> Pixels {
        self.painted.side.as_ref().map_or(px(0.), |side| side.width)
    }
}

/// One pane of the window, of two at most, and what is to be painted in it.
pub struct PaneToPaint {
    pane: Buffer,
    bounds: Bounds<Pixels>,
    prepainted: Prepainted,
    /// Whether a line is pushed out or a glow fades in it.
    an_agents_change_goes_on: bool,
}

impl PaneToPaint {
    /// Paints what is behind the rows, the rows and the open text, and nothing of them beside the pane: a header or a
    /// status can be longer than it is wide.
    fn paint(&self, window: &mut Window, cx: &mut App) {
        let PaneToPaint {
            bounds, prepainted, ..
        } = self;
        within(*bounds, window, |window| {
            paint_behind_the_letters(prepainted, *bounds, window);
            paint_the_letters(prepainted, *bounds, window, cx);
            paint_the_open_text(prepainted, *bounds, window, cx);
        });
    }

    fn has_the_keys(&self) -> bool {
        self.prepainted.painted.frame.has_the_keys
    }

    fn has_something_on_its_way(&self) -> bool {
        let has_a_light = self.prepainted.painted.light.is_some();
        has_a_light || self.an_agents_change_goes_on || !self.prepainted.moving.is_at_rest()
    }

    fn as_painted(&self) -> (Buffer, Painted) {
        (self.pane, self.prepainted.painted.clone())
    }
}

/// A frame with everything in its place, and where that is for what moves.
struct StillFrame {
    painted: Painted,
    palette: Palette,
    places: Places,
    homes: Homes,
    rows: Vec<RowAt>,
    side_lines: Vec<SideLine>,
    open_text_line: Option<ShapedLine>,
}

/// A shaped row and the number of the row it is painted on, from 0 at the top.
struct PlacedLine {
    row: usize,
    line: ShapedLine,
}

/// Something shaped of the tree beside the text, and where that is painted: a text at the left edge, or a mark.
struct SideLine {
    row: usize,
    x: Pixels,
    line: ShapedLine,
}

impl Element for FrameElement {
    type RequestLayoutState = ();
    type PrepaintState = Vec<PaneToPaint>;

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

    /// Holds the focus, works out the rows and columns from the element's size, tells the window, and shapes
    /// what each pane has to show then. The window says how far on its way the text of each is.
    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<PaneToPaint> {
        let focus = self.window.read(cx).focus_handle().clone();
        window.set_focus_handle(&focus, cx);
        let rows = rows_that_fit(bounds.size.height);
        let space = width_of_a_space(window);
        let columns = columns_that_fit(bounds.size.width, space);
        self.window.update(cx, |document, cx| {
            document.tell_the_size(rows.saturating_sub(1), columns, window, cx);
            document.tell_the_time(window, cx);
        });
        let panes = parts_of_the_panes(bounds, self.window.read(cx).panes(), space);
        let to_paint = panes
            .into_iter()
            .map(|(pane, bounds)| self.prepaint_the_pane(pane, rows, bounds, window, cx));
        to_paint.collect()
    }

    /// Paints each pane, what is behind its rows before these and the open text last, listens to the wheel, the keys, the
    /// pointers and the input method, and tells the window what it painted.
    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        panes: &mut Vec<PaneToPaint>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for pane in panes.iter() {
            pane.paint(window, cx);
        }
        paint_the_line_between(panes, bounds, window);
        listen_to_the_keys(&self.window, window);
        for pane in panes.iter() {
            self.listen_in(pane, window, cx);
        }
        if panes.iter().any(PaneToPaint::has_something_on_its_way) {
            window.request_animation_frame();
        }
        let painted = panes.iter().map(PaneToPaint::as_painted).collect();
        self.window.update(cx, |document, cx| {
            document.has_painted(painted, window, cx);
        });
    }
}

/// Everything `frame` needs to be painted in `palette` where `rows` rows fit.
fn still_frame_of(
    frame: Frame,
    palette: Palette,
    rows: usize,
    width: Pixels,
    change: AgentsChange,
    window: &Window,
) -> StillFrame {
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
    let side = painted_side(&frame, &places, &palette, space);
    let side_lines = side.iter().flat_map(|side| lines_of_the_side(side, window));
    let side_lines = side_lines.collect();
    let width_for_the_text = width - width_of_the_side(&frame, space);
    let open_text_line = line_of_the_open_text(&frame, &palette, window);
    let room = width - MARGIN;
    let status_row_x = x_of_the_status_row(&frame, &lines, open_text_line.as_ref(), room);
    let cursor = painted_cursor(&frame, &places, &lines, space, status_row_x);
    let open_text = painted_open_text(cursor.as_ref(), open_text_line.as_ref(), room);
    let cursor = open_text.as_ref().map(cursor_after).or(cursor);
    let (composition, typed_so_far) = match frame.composition {
        Some(_) => (open_text, None),
        None => (None, open_text),
    };
    let text = &lines[places.text.clone()];
    let bands = painted_bands(&frame, text, &palette, width_for_the_text);
    let painted = Painted {
        background: palette.background,
        bands: with_the_glows(bands, &change.fading, &palette),
        at_work: headers_at_work(&frame, text, width_for_the_text),
        light: None,
        margin: painted_margin(&frame, text),
        tints: painted_tints(&placed, &lines),
        found: painted_matches(&frame, text, &palette, space),
        selected: painted_spans(&frame, text, space),
        cursor,
        composition,
        typed_so_far,
        rows: placed.into_iter().map(|placed| placed.runs).collect(),
        pushed: change.pushed,
        star_in_the_margin: star_in_the_margin(&frame, &palette, status_row_x),
        side,
        start_page_x: painted_start_page_x(&frame, space, width_for_the_text),
        cursor_corners: None,
        text_away: px(0.),
        rows_beside: Vec::new(),
        frame,
    };
    let star = painted.star_in_the_margin.as_ref();
    let star = star.and_then(|star| star_in_its_place(star, &places, window));
    let rows = rows_in_their_places(lines, &painted, &palette, &places, status_row_x, window);
    StillFrame {
        homes: homes_of(&painted, &places, space),
        rows: rows.into_iter().chain(star).collect(),
        side_lines,
        painted,
        palette,
        places,
        open_text_line,
    }
}

/// `still` as it is painted now, with its text on the way to its place. The first row, which has the header of the
/// block that is seen, the rows of a list or a panel, and the status row are in their places.
fn on_its_way(
    still: StillFrame,
    pane: Buffer,
    document: &Entity<DocumentWindow>,
    window: &Window,
    cx: &mut App,
) -> Prepainted {
    let StillFrame {
        mut painted,
        palette,
        places,
        homes,
        rows: mut in_place,
        side_lines,
        open_text_line,
    } = still;
    let first_below = top_of(places.rows_for_the_text());
    let below = in_place.split_off(in_place.partition_point(|at| at.top < first_below));
    let that_slide = in_place.drain(rows_that_slide(&homes, &places));
    let of_the_frame = SlidingRows {
        scrolled: painted.frame.scrolled,
        rows: that_slide.map(|at| at.drawn).collect(),
        room: places.rows_for_the_text(),
    };
    let (moving, in_sight) = document.update(cx, |document, cx| {
        let motion = document.motion_mut(pane);
        let moving = motion.moved_on(homes, cx);
        let text_away = in_pixels_of_the_display(moving.text_away(), window);
        (moving, motion.rows_in_sight(of_the_frame, text_away))
    });
    painted.cursor_corners = moving.cursor_corners();
    painted.text_away = in_sight.text_away;
    painted.rows_beside = in_sight.beside;
    Prepainted {
        sliding: in_sight.rows,
        in_place,
        below,
        side_lines,
        painted,
        palette,
        places,
        moving,
        open_text_line,
    }
}

/// Which rows of the frame slide: all rows of text but the first, and none of a panel.
fn rows_that_slide(homes: &Homes, places: &Places) -> Range<usize> {
    match homes.scrolled {
        Some(_) => places.text.end.min(1)..places.text.end,
        None => 0..0,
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

/// The open text goes where the cursor would be without it, and nowhere when that is not shown. Where it would go past
/// `room`, the edge of the window, it begins as much further left as shows its end and the bar behind that: `日本` at the
/// edge begins its own width and that of the bar before it.
fn painted_open_text(
    cursor: Option<&PaintedCursor>,
    line: Option<&ShapedLine>,
    room: Pixels,
) -> Option<PaintedOpenText> {
    let (cursor, line) = (cursor?, line?);
    let width = line.width();
    let its_end_is_seen = room - width - BAR_WIDTH;
    Some(PaintedOpenText {
        row: cursor.row,
        x: cursor.x.min(its_end_is_seen).max(px(0.)),
        width,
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

/// `bands` with what is left of each glow that fades over them.
fn with_the_glows(
    bands: Vec<PaintedTint>,
    fading: &[GlowFading],
    palette: &Palette,
) -> Vec<PaintedTint> {
    let left_on = |row| {
        let glow = fading.iter().find(|glow| glow.row == row);
        glow.map_or(0., |glow| glow.left)
    };
    let with_its_glow = |band: PaintedTint| {
        let glow = palette.at_work_band().opacity(left_on(band.span.row));
        PaintedTint {
            color: band.color.blend(glow),
            ..band
        }
    };
    bands.into_iter().map(with_its_glow).collect()
}

/// The panel's cursor is a row and not a character. Its title is on row 0.
fn row_with_the_panels_cursor(frame: &Frame) -> Option<usize> {
    Some(1 + frame.panel.as_ref()?.cursor?)
}

/// The color of the band behind `shown`, which only a header has.
fn band_behind(shown: &Row, palette: &Palette) -> Option<Hsla> {
    match shown {
        Row::Header {
            at_work: Some(_), ..
        } => Some(palette.at_work_band()),
        Row::Header {
            has_the_cursor: true,
            ..
        } => Some(palette.header_band_here),
        Row::Header { .. } => Some(palette.header_band),
        Row::Gap | Row::Line { .. } | Row::Doing { .. } => None,
    }
}

/// Where the headers of what agents work at are among `text`, the rows of the frame as they are placed: each from the left
/// edge to `width`.
fn headers_at_work(frame: &Frame, text: &[PlacedLine], width: Pixels) -> Vec<PaintedSpan> {
    let is_at_work = |shown: &Row| {
        matches!(
            shown,
            Row::Header {
                at_work: Some(_),
                ..
            }
        )
    };
    text.iter()
        .zip(&frame.rows)
        .filter(|(_, shown)| is_at_work(shown))
        .map(|(placed, _)| PaintedSpan {
            row: placed.row,
            from_x: px(0.),
            to_x: width,
        })
        .collect()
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
        Row::Gap | Row::Header { .. } | Row::Doing { .. } => &[],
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
        _ if !frame.has_the_keys => None,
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
            CursorShape::Block | CursorShape::Hollow => (next_x - x).max(BAR_WIDTH),
        },
        shape: cursor.shape,
    })
}

fn painted_start_page_x(frame: &Frame, space: Pixels, width: Pixels) -> Option<Pixels> {
    let page = frame.start_page.as_ref()?;
    Some(left_of_the_page(page, space, width))
}

/// The tree of `frame` beside the text, where a space is `space` wide. `None` while it is closed.
fn painted_side(
    frame: &Frame,
    places: &Places,
    palette: &Palette,
    space: Pixels,
) -> Option<PaintedSide> {
    let side = frame.side.as_ref()?;
    let width = width_of_the_side(frame, space);
    let rows = rows_of_the_side(frame, palette, places);
    let with_the_cursor = side.cursor.filter(|row| *row < rows.len());
    let band = with_the_cursor.map(|row| PaintedTint {
        color: palette.header_band_here,
        span: PaintedSpan {
            row,
            from_x: px(0.),
            to_x: width,
        },
    });
    let x_of_the_marks = width - space * 2.;
    let marks = marks_of_the_side(frame, palette, places).into_iter();
    Some(PaintedSide {
        width,
        rows,
        marks: marks
            .map(|(row, run)| PaintedSideMark {
                row,
                x: x_of_the_marks,
                run,
            })
            .collect(),
        band,
    })
}

/// The texts of the rows of the tree and its marks, shaped.
fn lines_of_the_side(side: &PaintedSide, window: &Window) -> Vec<SideLine> {
    let texts = side.rows.iter().enumerate();
    let texts = texts.map(|(row, run)| (row, px(0.), run));
    let marks = side.marks.iter().map(|mark| (mark.row, mark.x, &mark.run));
    texts
        .chain(marks)
        .map(|(row, x, run)| SideLine {
            row,
            x,
            line: shaped(std::slice::from_ref(run), window),
        })
        .collect()
}

/// The rows of the frame in their places. `lines` are their texts, and `painted` says what goes with each.
fn rows_in_their_places(
    lines: Vec<PlacedLine>,
    painted: &Painted,
    palette: &Palette,
    places: &Places,
    status_row_x: Pixels,
    window: &Window,
) -> Vec<RowAt> {
    let start_page_x = painted.start_page_x.unwrap_or_default();
    let x_of = |row| match places.what_is_on(row) {
        CursorIsOn::TheStatusRow => status_row_x,
        CursorIsOn::TheText if places.start_page.contains(&row) => start_page_x,
        CursorIsOn::TheText => px(0.),
    };
    let row_at = |PlacedLine { row, line }: PlacedLine| RowAt {
        top: top_of(row),
        drawn: DrawnRow {
            line,
            push: painted.push_on(row, window),
            x: x_of(row),
            band: painted.band_on(row),
            is_at_work: painted.is_at_work_on(row),
            behind: painted.stretches_on(row, palette.selection),
            margin: painted.margin_of(row),
        },
    };
    lines.into_iter().map(row_at).collect()
}

/// The star left of the status row, which moves none of its text. There is none where the line of a prompt begins further
/// left than the text does, as its letters are in the margin then.
fn star_in_the_margin(
    frame: &Frame,
    palette: &Palette,
    status_row_x: Pixels,
) -> Option<PaintedRun> {
    let is_free = status_row_x >= px(0.);
    (frame.star_in_the_margin && is_free).then(|| star_run(frame.stars_are, palette))
}

/// `star` on the status row, in the margin: it ends where the text begins.
fn star_in_its_place(star: &PaintedRun, places: &Places, window: &Window) -> Option<RowAt> {
    let line = shaped(std::slice::from_ref(star), window);
    Some(RowAt {
        top: top_of(places.status?),
        drawn: DrawnRow {
            push: None,
            x: -line.width(),
            line,
            band: None,
            is_at_work: false,
            behind: Vec::new(),
            margin: Margin::Nothing,
        },
    })
}

/// Where what moves belongs in the frame of `painted`. `column` is the width of one column.
fn homes_of(painted: &Painted, places: &Places, column: Pixels) -> Homes {
    let cursor = painted.cursor.as_ref().map(|cursor| CursorHome {
        bounds: on_row(cursor.row, cursor.x, cursor.width, Bounds::default()),
        on: places.what_is_on(cursor.row),
    });
    Homes {
        cursor,
        column,
        ..homes_of_the_text(&painted.frame, places)
    }
}

/// Where the text of `frame` belongs, and no cursor. There is none behind a panel and in a document with no block.
pub(crate) fn homes_of_the_text(frame: &Frame, places: &Places) -> Homes {
    Homes {
        scrolled: (!frame.rows.is_empty()).then_some(frame.scrolled),
        rows: places.rows_for_the_text(),
        ..Homes::default()
    }
}

/// `distance` in whole pixels of the display. A letter goes on a whole one, so what is behind it does too.
fn in_pixels_of_the_display(distance: Pixels, window: &Window) -> Pixels {
    let scale = window.scale_factor();
    (distance * scale).round() / scale
}

/// Paints the line between the two of `panes`, from the top of the element at `bounds` to its bottom. One alone has none.
fn paint_the_line_between(panes: &[PaneToPaint], bounds: Bounds<Pixels>, window: &mut Window) {
    if let [left, _] = panes {
        let line = size(LINE_BETWEEN, bounds.size.height);
        let covered = Bounds::new(left.bounds.top_right(), line);
        let color = left.prepainted.palette.header_band_here;
        window.paint_quad(fill(covered, color));
    }
}

/// Paints the background, then what is behind the rows that slide, then the ground of a list, then what is behind
/// these rows, as letters of a list are marked on its ground, then the cursor. All of it goes before the letters, so that
/// every character is read on top.
fn paint_behind_the_letters(prepainted: &Prepainted, bounds: Bounds<Pixels>, window: &mut Window) {
    let Prepainted {
        painted,
        palette,
        places,
        ..
    } = prepainted;
    let part_of_the_text = prepainted.part_of_the_text(bounds);
    window.paint_quad(fill(bounds, painted.background));
    within(
        places.where_the_text_slides(part_of_the_text),
        window,
        |window| paint_behind(&prepainted.sliding, prepainted, part_of_the_text, window),
    );
    for row in places.keys.clone().chain(places.choices.clone()) {
        let covered = on_row(row, px(0.), bounds.size.width, bounds);
        window.paint_quad(fill(covered, palette.key_list));
    }
    paint_behind(&prepainted.in_place, prepainted, part_of_the_text, window);
    paint_behind(&prepainted.below, prepainted, bounds, window);
    paint_behind_the_side(prepainted, bounds, window);
    paint_the_cursor(prepainted, past_the_margin(bounds), window);
}

/// Paints the ground of the tree beside the text, which is that of the lists, and the band of the row with its cursor.
fn paint_behind_the_side(prepainted: &Prepainted, bounds: Bounds<Pixels>, window: &mut Window) {
    let Some(side) = &prepainted.painted.side else {
        return;
    };
    let ground = prepainted.part_of_the_side(bounds);
    window.paint_quad(fill(ground, prepainted.palette.key_list));
    if let Some(PaintedTint { span, color }) = &side.band {
        let covered = on_row(span.row, span.from_x, span.to_x - span.from_x, bounds);
        window.paint_quad(fill(covered, *color));
    }
}

/// Paints the band of each header, the colors behind code and over them what is selected, and the marks in the margin.
fn paint_behind(
    rows: &[RowAt],
    prepainted: &Prepainted,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let palette = &prepainted.palette;
    let text = past_the_margin(bounds);
    for at in rows {
        if let Some(color) = at.drawn.band {
            let covered = at_height(at.top, px(0.), bounds.size.width, bounds);
            window.paint_quad(fill(covered, color));
            let light = prepainted.painted.light.as_ref();
            if let Some(light) = light.filter(|_| at.drawn.is_at_work) {
                paint_the_light(light, covered, palette.at_work_light(), window);
            }
        }
        for Stretch { across, color } in &at.drawn.behind {
            let covered = at_height(at.top, across.start, across.end - across.start, text);
            window.paint_quad(fill(covered, *color));
        }
        paint_the_mark(at, palette, bounds, window);
    }
}

/// Paints in the margin whether the line is to review: a bar as high as the row before a line that an agent wrote, and
/// a short stroke at the top of the row below lines that were only taken out, or at the bottom of the row above them.
fn paint_the_mark(at: &RowAt, palette: &Palette, bounds: Bounds<Pixels>, window: &mut Window) {
    let bar = size(MARK_WIDTH, LINE_HEIGHT);
    let stroke = size(MARGIN - px(2.), MARK_WIDTH);
    let (down, covered) = match at.drawn.margin {
        Margin::Nothing => return,
        Margin::ToReview => (px(0.), bar),
        Margin::TakenOutAbove => (px(0.), stroke),
        Margin::TakenOutBelow => (LINE_HEIGHT - MARK_WIDTH, stroke),
    };
    let row = at_height(at.top, px(0.), MARGIN, bounds);
    let covered = Bounds::new(row.origin + point(px(0.), down), covered);
    window.paint_quad(fill(covered, palette.to_review));
}

/// Paints the cursor in its place, or the shape between its four corners while it is on its way.
fn paint_the_cursor(prepainted: &Prepainted, text: Bounds<Pixels>, window: &mut Window) {
    let Some(cursor) = &prepainted.painted.cursor else {
        return;
    };
    let color = prepainted.palette.cursor(cursor.shape);
    if let Some(corners) = prepainted.painted.cursor_corners {
        let corners = corners.map(|corner| text.origin + corner);
        let drawn = match cursor.shape {
            CursorShape::Hollow => PathBuilder::stroke(EDGE_OF_A_HOLLOW_CURSOR),
            CursorShape::Bar | CursorShape::Block => PathBuilder::fill(),
        };
        paint_between(&corners, drawn, color, window);
    } else if let Some(place) = prepainted.moving.cursor_bounds() {
        let covered = Bounds::new(text.origin + place.origin, place.size);
        window.paint_quad(match cursor.shape {
            CursorShape::Hollow => outline(covered, color, BorderStyle::Solid),
            CursorShape::Bar | CursorShape::Block => fill(covered, color),
        });
    }
}

/// Draws the shape between `corners`, filled or as its edge alone. One with no area is not filled: for a frame, a cursor
/// that turns over is a line.
fn paint_between(
    corners: &[Point<Pixels>],
    mut drawn: PathBuilder,
    color: Hsla,
    window: &mut Window,
) {
    drawn.add_polygon(corners, true);
    if let Ok(shape) = drawn.build() {
        window.paint_path(shape, color);
    }
}

fn paint_the_letters(
    prepainted: &Prepainted,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let part_of_the_text = prepainted.part_of_the_text(bounds);
    let text = past_the_margin(part_of_the_text);
    let slides_in = prepainted.places.where_the_text_slides(part_of_the_text);
    within(slides_in, window, |window| {
        paint_letters(&prepainted.sliding, text, window, cx);
    });
    paint_letters(&prepainted.in_place, text, window, cx);
    paint_letters(&prepainted.below, past_the_margin(bounds), window, cx);
    let side = prepainted.part_of_the_side(bounds);
    within(side, window, |window| {
        for SideLine { row, x, line } in &prepainted.side_lines {
            paint_line(line, on_row(*row, *x, side.size.width, side), window, cx);
        }
    });
}

/// The part of row `row` from `x` on, `width` wide, in an element at `bounds`.
pub(crate) fn on_row(
    row: usize,
    x: Pixels,
    width: Pixels,
    bounds: Bounds<Pixels>,
) -> Bounds<Pixels> {
    at_height(top_of(row), x, width, bounds)
}

/// How far row `row` belongs below the top of the window.
fn top_of(row: usize) -> Pixels {
    LINE_HEIGHT * row as f32
}

/// The same part of a row whose top is `top` below that of the element, wherever that is.
fn at_height(top: Pixels, x: Pixels, width: Pixels, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(bounds.origin + point(x, top), size(width, LINE_HEIGHT))
}

/// Paints the open text over the text after the cursor. That is hidden and not moved, as the
/// open text is not in the document yet.
fn paint_the_open_text(
    prepainted: &Prepainted,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let painted = &prepainted.painted;
    let (Some(open), Some(line)) = (painted.open_text(), &prepainted.open_text_line) else {
        return;
    };
    let (seen_in, away) = match prepainted.places.what_is_on(open.row) {
        CursorIsOn::TheText => (
            prepainted.places.where_the_text_slides(bounds),
            painted.text_away,
        ),
        CursorIsOn::TheStatusRow => (bounds, px(0.)),
    };
    within(seen_in, window, |window| {
        let text = past_the_margin(bounds);
        let covered = at_height(top_of(open.row) + away, open.x, open.width, text);
        window.paint_quad(fill(covered, painted.background));
        paint_line(line, covered, window, cx);
    });
}

/// Paints with `paint`, and nothing of it outside `seen_in`.
fn within(seen_in: Bounds<Pixels>, window: &mut Window, paint: impl FnOnce(&mut Window)) {
    window.with_content_mask(Some(ContentMask { bounds: seen_in }), paint);
}

fn paint_letters(rows: &[RowAt], text: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    for RowAt { top, drawn } in rows {
        let covered = at_height(*top, drawn.x, text.size.width, text);
        match &drawn.push {
            Some(push) => paint_the_push(push, covered, window, cx),
            None => paint_line(&drawn.line, covered, window, cx),
        }
    }
}

/// Paints both lines of `push`, and nothing of them outside their row at `covered`.
fn paint_the_push(push: &LinesOfAPush, covered: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    within(covered, window, |window| {
        for (line, place) in push.in_their_places(covered) {
            paint_line(line, place, window, cx);
        }
    });
}

/// Paints `line` from the left edge of `covered` on.
fn paint_line(line: &ShapedLine, covered: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let painted = line.paint(
        covered.origin,
        LINE_HEIGHT,
        TextAlign::Left,
        None,
        window,
        cx,
    );
    if let Err(error) = painted {
        log::warn!("{}", unpainted_row_text(&error));
    }
}

fn unpainted_row_text(error: &dyn std::fmt::Display) -> String {
    format!("a row was not painted: {error}")
}
