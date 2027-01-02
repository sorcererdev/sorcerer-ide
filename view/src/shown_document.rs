//! The document as the window shows it: its text, the rows it is drawn as, and where the window
//! stands in them.

use sorcerer_ide::kernel::sought::Sought;
use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock, WireBlockChange, WireMade};

use crate::actions::action::Target;
use crate::color::colors::Colors;
use crate::copy::{Applied, Blocks, DocumentCopy, Told};
use crate::effect::ColorsOwed;
use crate::frame::{Cursor, CursorShape, Row};
use crate::input::{Colored, Pointer};
use crate::kept_blocks::KeptBlocks;
use crate::layout::{Arrival, DocumentLayout};
use crate::local_time::LocalTime;
use crate::progress::ProgressTold;
use crate::role_header::the_answer_to;
use crate::scroll::Scroll;
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::targets::{Ground, Steps, rows_the_window_moves};
use crate::selections::text::{DocumentText, Place};
use crate::to_review::SaidToReview;

/// The copy of a document, the rows laid out from it, and the part of them in the window. The rows
/// are always those of the copy, and the window always stands among them.
///
/// With version A of `fixed_clock.rs` as its one block there are 39 rows, a header and 38 lines. A
/// window of 20 rows then stands at row 19 at most.
#[derive(Default)]
pub(crate) struct ShownDocument {
    copy: DocumentCopy,
    layout: DocumentLayout,
    scroll: Scroll,
    /// The rows that a person has scrolled the window by.
    scrolled: i64,
    /// What the last new size of the window held on to. `None` once the text was laid out again.
    held: Option<HeldPlace>,
}

/// A place in the text that stays where it is in the window while that gets another width or height.
#[derive(Clone, Copy)]
struct HeldPlace {
    seen: Position,
    /// How many rows it was below the top row of the window.
    rows_above: usize,
    /// Where the cursor was, and the top row that the window was left at. With either of them another now, something
    /// else has moved since, and this holds no more.
    cursor: Option<Position>,
    top: usize,
}

/// A row of text that is seen: the place of the cursor on it, or its start, and how many rows it is below the top row of
/// the window.
#[derive(Clone, Copy)]
pub(crate) struct RowSeen {
    pub(crate) at: SeenAt,
    pub(crate) rows_above: usize,
}

/// What is read on a row.
#[derive(Clone, Copy)]
pub(crate) enum SeenAt {
    /// The text of a block.
    Text(Position),
    /// The words that the agent of the block `asked` writes, from `byte` of them on.
    OfAnAnswer { asked: u64, byte: usize },
}

/// Whether a row that was seen is still there to be held.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    IsWhereItWas,
    IsGone,
}

impl ShownDocument {
    /// This with the times in the headers as `time` has them. It is said before any text comes.
    pub(crate) fn with_local_time(self, time: LocalTime) -> ShownDocument {
        ShownDocument {
            layout: self.layout.with_local_time(time),
            ..self
        }
    }

    /// Changes the text as `reply` says, lays out again what is not as it was, and pulls the window
    /// back to where the rows now allow.
    pub(crate) fn take_reply(&mut self, reply: &Reply, kept: &KeptBlocks, colors: &dyn Colors) {
        let copy = std::mem::take(&mut self.copy).after(reply);
        self.copy = match reply {
            Reply::Ok(Answer::Document(_)) => copy.with_the_kept(kept),
            _ => copy,
        };
        self.lay_out_again(Arrival::FromElsewhere, colors);
    }

    /// Applies `changes` to the text, as [`DocumentCopy::after_changes`] does, and says what was
    /// applied. `made` numbers those that are the view's own edits. The text is laid out at each step from those to
    /// the changes of others and back, as only the others' have a block find anew what it hides.
    pub(crate) fn take_changes(
        &mut self,
        made: &[WireMade],
        changes: &[WireBlockChange],
        colors: &dyn Colors,
    ) -> Applied {
        let arrival_of = |change: &WireBlockChange| match self.copy.is_own(change, made) {
            true => Arrival::TypedHere,
            false => Arrival::FromElsewhere,
        };
        let runs: Vec<(Arrival, &[WireBlockChange])> = changes
            .chunk_by(|one, next| arrival_of(one) == arrival_of(next))
            .map(|run| (arrival_of(&run[0]), run))
            .collect();
        runs.into_iter()
            .fold(Applied::nothing(), |applied, (arrival, run)| {
                applied.and_then(self.take_a_run(run, arrival, colors))
            })
    }

    /// Applies `changes`, all of which came as `arrival` says.
    fn take_a_run(
        &mut self,
        changes: &[WireBlockChange],
        arrival: Arrival,
        colors: &dyn Colors,
    ) -> Applied {
        let (copy, applied) = std::mem::take(&mut self.copy).after_changes(changes);
        self.copy = copy;
        if applied.blocks == Blocks::Changed {
            self.lay_out_again(arrival, colors);
        }
        applied
    }

    /// Marks the blocks of `file` as saved or not, now that it was written at `version`.
    pub(crate) fn take_save(&mut self, file: &str, version: &str, colors: &dyn Colors) {
        self.copy = std::mem::take(&mut self.copy).after_a_save(file, version);
        self.lay_out_again(Arrival::FromElsewhere, colors);
    }

    /// Marks the lines that are to review, as [`DocumentCopy::after_what_is_to_review`] does. No row comes or goes
    /// with a mark, and none is laid out again.
    pub(crate) fn take_what_is_to_review(&mut self, said: &SaidToReview) {
        self.copy = std::mem::take(&mut self.copy).after_what_is_to_review(said);
    }

    /// Shows block number `block` as lost, as [`DocumentCopy::after_a_loss`] does.
    pub(crate) fn take_loss(&mut self, block: u64, list: u64, colors: &dyn Colors) -> Told {
        let (copy, told) = std::mem::take(&mut self.copy).after_a_loss(block, list);
        self.show_what_was_told(copy, told, colors)
    }

    /// Shows the blocks of `order`, as [`DocumentCopy::after_the_list`] does.
    pub(crate) fn take_list(
        &mut self,
        list: u64,
        order: &[u64],
        blocks: &[WireBlock],
        kept: &KeptBlocks,
        colors: &dyn Colors,
    ) -> Told {
        let (copy, told) = std::mem::take(&mut self.copy).after_the_list(list, order, blocks);
        let copy = match told {
            Told::Taken => copy.with_the_kept(kept),
            Told::HadIt | Told::ToReadAgain => copy,
        };
        self.show_what_was_told(copy, told, colors)
    }

    /// Shows the blocks `numbers` no longer, which had stayed though the core's list has them no more.
    pub(crate) fn let_go_of(&mut self, numbers: &[u64], colors: &dyn Colors) {
        self.copy = std::mem::take(&mut self.copy).without(numbers);
        self.lay_out_again(Arrival::WithTheList, colors);
    }

    fn show_what_was_told(&mut self, copy: DocumentCopy, told: Told, colors: &dyn Colors) -> Told {
        self.copy = copy;
        if told == Told::Taken {
            self.lay_out_again(Arrival::WithTheList, colors);
        }
        told
    }

    /// Lays out again what is not as it was, now that the copy has changed, and pulls the window back to
    /// where the rows now allow. `arrival` says how the texts that are new have come.
    fn lay_out_again(&mut self, arrival: Arrival, colors: &dyn Colors) {
        let before = std::mem::take(&mut self.layout);
        self.layout = DocumentLayout::after(before, self.copy.blocks(), arrival, colors);
        self.scroll = self.scroll.within(self.layout.total_rows());
        // It was a place in the text of before.
        self.held = None;
    }

    /// The colors to be worked out next for a block, as [`DocumentLayout::next_colors_owed`] gives them.
    pub(crate) fn next_colors_owed(&mut self) -> Option<ColorsOwed> {
        self.layout.next_colors_owed()
    }

    /// Shows a block in its colors, as [`DocumentLayout::take_colors`] does.
    pub(crate) fn take_colors(&mut self, colored: Colored) {
        self.layout.take_colors(colored);
    }

    pub(crate) fn copy(&self) -> &DocumentCopy {
        &self.copy
    }

    /// The blocks, top first.
    pub(crate) fn blocks(&self) -> &[WireBlock] {
        self.copy.blocks()
    }

    /// The text as lines, for the selections to move in.
    pub(crate) fn text(&self) -> DocumentText<'_> {
        self.layout.text(self.copy.blocks())
    }

    /// The rows in the window, `covered` being what the selections cover. A window of 20 rows over
    /// 39 gives the header and lines 1 to 19; a window of no rows gives none. `now` is the time, in seconds since the start
    /// of 1970.
    pub(crate) fn rows_in_the_window(
        &self,
        covered: &[Covered],
        cursor: Option<Position>,
        now: Option<u64>,
    ) -> Vec<Row> {
        self.layout.rows(
            self.copy.blocks(),
            self.scroll.top(),
            self.scroll.rows_shown(),
            covered,
            cursor,
            now,
        )
    }

    /// The cursor at `position`, or `None` when its row is not in the window.
    pub(crate) fn cursor_at(&self, position: Position, shape: CursorShape) -> Option<Cursor> {
        let place = self.text().place_of(position)?;
        self.shows_the_line_on(place.row).then(|| Cursor {
            row: place.row - self.scroll.top(),
            column: place.column,
            shape,
        })
    }

    /// The place in the text nearest to `pointer`. `None` where no text is shown, and on what an agent at work does or writes:
    /// that is no text, and the nearest can be many windows away.
    pub(crate) fn position_nearest_to(&self, pointer: Pointer) -> Option<Position> {
        // Over the header of an open block it goes to what is below that.
        let row = self.scroll.top().saturating_add(pointer.row);
        let row = row.max(self.first_row_with_a_line());
        if self.layout.is_of_no_block(row) {
            return None;
        }
        let column = pointer.column;
        self.text().nearest_to_place(Place { row, column })
    }

    /// The rows of the window, those of an open list too.
    pub(crate) fn window_height(&self) -> usize {
        self.scroll.height()
    }

    /// The rows of the window that no open list has taken.
    pub(crate) fn rows_shown(&self) -> usize {
        self.scroll.rows_shown()
    }

    /// Makes the window `rows` rows tall. With the line of `cursor` in sight, the window moves by
    /// as little as will keep it there: with line 38 at the bottom of 20 rows, 5 rows show lines 34
    /// to 38. With 20 rows again it shows what it did before.
    pub(crate) fn resize_the_window(&mut self, rows: usize, cursor: Option<Position>) {
        let held = self.place_held(cursor);
        self.scroll = self.scroll.resized(rows, self.layout.total_rows());
        self.stand_at(held);
    }

    /// Leaves the last `taken` rows of the window to something else: 17 of 20 to the full list of keys.
    /// When `kept` is among the rows shown, the window moves by as little as will keep it there.
    pub(crate) fn give_up_rows(&mut self, taken: usize, kept: Option<Position>) {
        let scroll = self.scroll.with_rows_taken(taken, self.layout.total_rows());
        self.scroll_keeping(kept, scroll);
    }

    /// Makes `scroll` where the window stands. When `kept` is among the rows shown before, the
    /// window moves by as little as will have it among those shown now.
    fn scroll_keeping(&mut self, kept: Option<Position>, scroll: Scroll) {
        let rows_kept = kept
            .and_then(|position| self.text().rows_showing(position))
            .filter(|rows| self.shows_the_line_on(*rows.end()));
        self.scroll = rows_kept.map_or(scroll, |rows| scroll.showing(rows));
    }

    /// Moves the window by `rows`, down when positive, as far as there are rows.
    pub(crate) fn move_the_window(&mut self, rows: i32) {
        self.scroll_to(self.scroll.scrolled(rows, self.layout.total_rows()));
    }

    /// Moves the window by as little as will have the line of `position` seen, below the header that is its first
    /// row. In a window of one row there is no room for it.
    pub(crate) fn show(&mut self, position: Position) {
        self.scroll_to(self.scroll_showing(position));
    }

    /// The same for a text that has changed around `position`: nobody has scrolled, so nothing is counted.
    pub(crate) fn keep_in_sight(&mut self, position: Position) {
        self.scroll = self.scroll_showing(position);
    }

    /// The window moved by as little as will show `position`, or as it is where that has no row.
    fn scroll_showing(&self, position: Position) -> Scroll {
        let rows = self.text().rows_showing(position);
        rows.map_or(self.scroll, |rows| self.scroll.showing(rows))
    }

    /// Has the window begin at the row above the line of `position`, which the line is then seen below, or as near to
    /// that as the rows allow. A program settles its view before its window has any rows: [`ShownDocument::show`]
    /// moves nothing then, and this holds once the window has them.
    pub(crate) fn begin_at(&mut self, position: Position) {
        if let Some(rows) = self.text().rows_showing(position) {
            let total = self.layout.total_rows();
            self.scroll = self.scroll.beginning_at(*rows.start(), total);
        }
    }

    /// Breaks the lines for a window of so many `columns`. The row of `cursor` stays as far below the top of the window
    /// as it was, or with the cursor out of sight the first row that is seen, or as near to that as the rows allow.
    /// Nobody has scrolled, so nothing is counted.
    pub(crate) fn take_the_width(&mut self, columns: usize, cursor: Option<Position>) {
        let held = self.place_held(cursor);
        let layout = std::mem::take(&mut self.layout);
        self.layout = layout.in_columns(columns, self.copy.blocks());
        self.stand_at(held);
    }

    /// The place that a new size of the window holds on to: the one that the last new size held, while the window and
    /// the cursor are still where that left them, or else the cursor's, or with the cursor out of sight that of the
    /// first row that is seen. So a size there and back shows the same rows again, over however many steps.
    fn place_held(&self, cursor: Option<Position>) -> Option<HeldPlace> {
        let is_as_it_was_left =
            |held: &HeldPlace| held.cursor == cursor && held.top == self.scroll.top();
        self.held.filter(is_as_it_was_left).or_else(|| {
            let (seen, rows_above) = cursor
                .and_then(|cursor| self.seen_at(cursor))
                .or_else(|| self.first_row_seen())?;
            Some(HeldPlace {
                seen,
                rows_above,
                cursor,
                top: self.scroll.top(),
            })
        })
    }

    /// Has the window begin as far above the place of `held` as it did, or as near to that as the rows and the height
    /// allow. The cursor stays in sight if it is what is held.
    fn stand_at(&mut self, held: Option<HeldPlace>) {
        let Some(held) = held else {
            self.scroll = self.scroll.within(self.layout.total_rows());
            return;
        };
        self.begin_above(held.seen, held.rows_above);
        if held.cursor == Some(held.seen) {
            self.keep_in_sight(held.seen);
        }
        self.held = Some(HeldPlace {
            top: self.scroll.top(),
            ..held
        });
    }

    /// `position` and how many rows it is below the top row of the window, or `None` where it is not in the window.
    fn seen_at(&self, position: Position) -> Option<(Position, usize)> {
        let row = self.text().row_at(position)?;
        let is_seen = self.shows_the_line_on(row);
        is_seen.then(|| (position, row - self.scroll.top()))
    }

    /// The start of the first row of text that is seen, and how many rows it is below the top row of the window. `None`
    /// where no text is shown.
    pub(crate) fn first_row_seen(&self) -> Option<(Position, usize)> {
        let text = self.text();
        let number = text.row_on_or_below(self.first_row_with_a_line())?;
        let row = text.text_row(number)?;
        let rows_above = number.saturating_sub(self.scroll.top());
        Some((row.at(row.start()), rows_above))
    }

    /// Has the window begin `rows` above the row of `position`, or as near to that as the rows allow, and be scrolled
    /// by as much as it was then, `scrolled`. It undoes what has moved the window since
    /// [`ShownDocument::first_row_seen`] and [`ShownDocument::scrolled`] gave the three. So only what the person moved
    /// it by is taken back in the count, and not the rows that it gave way to a list by.
    pub(crate) fn go_back_above(&mut self, position: Position, rows: usize, scrolled: i64) {
        self.begin_above(position, rows);
        self.scrolled = scrolled;
    }

    /// How many rows `position` is below the top row of the window, or `None` where it is not in the window.
    pub(crate) fn rows_above(&self, position: Position) -> Option<usize> {
        self.seen_at(position).map(|(_, rows)| rows)
    }

    /// Has the window begin `rows` above the row of `position`, or as near to that as the rows allow, with the position in
    /// sight. It is for a text that has changed around it: nobody has scrolled, so nothing is counted.
    pub(crate) fn stay_below_the_top(&mut self, position: Position, rows: usize) {
        self.begin_above(position, rows);
        self.keep_in_sight(position);
    }

    /// Has the window begin `rows` above the row of `position`, or as near to that as the rows allow. A place that no
    /// row shows moves nothing.
    pub(crate) fn begin_above(&mut self, position: Position, rows: usize) {
        if let Some(row) = self.text().row_at(position) {
            let total = self.layout.total_rows();
            self.scroll = self.scroll.beginning_at(row.saturating_sub(rows), total);
        }
    }

    /// The rows of text that are seen, for one of them to be held where it is while the list of blocks changes: first that
    /// of `cursor`, if it is seen, and then each one from the top on.
    pub(crate) fn rows_to_hold(&self, cursor: Option<Position>) -> Vec<RowSeen> {
        let top = self.scroll.top();
        let of_the_cursor = cursor.and_then(|cursor| {
            let (at, rows_above) = self.seen_at(cursor)?;
            let at = SeenAt::Text(at);
            Some(RowSeen { at, rows_above })
        });
        let in_the_window = self.first_row_with_a_line()..top + self.scroll.rows_shown();
        let from_the_top = in_the_window.filter_map(|number| {
            let at = self.what_is_on(number)?;
            let rows_above = number - top;
            Some(RowSeen { at, rows_above })
        });
        of_the_cursor.into_iter().chain(from_the_top).collect()
    }

    /// The start of what is to be read on the row `number`, or `None` where that is a header, a gap or the line of an agent.
    fn what_is_on(&self, number: usize) -> Option<SeenAt> {
        if let Some(row) = self.text().text_row(number) {
            return Some(SeenAt::Text(row.at(row.start())));
        }
        let (asked, byte) = self.layout.place_in_an_answer(number)?;
        Some(SeenAt::OfAnAnswer { asked, byte })
    }

    /// Has the window begin `rows_above` above the row that `at` is on now, or as near to that as the rows allow. It says
    /// whether there is such a row: where there is none, nothing moves.
    pub(crate) fn hold(&mut self, at: SeenAt, rows_above: usize) -> Held {
        let row = match at {
            SeenAt::Text(position) => self.text().row_at(position),
            SeenAt::OfAnAnswer { asked, byte } => self.row_of_an_answer(asked, byte),
        };
        let Some(row) = row else {
            return Held::IsGone;
        };
        let total = self.layout.total_rows();
        self.scroll = self
            .scroll
            .beginning_at(row.saturating_sub(rows_above), total);
        Held::IsWhereItWas
    }

    /// The row with `byte` of the answer to the block `asked`: of its words while they are written, and then of its block.
    fn row_of_an_answer(&self, asked: u64, byte: usize) -> Option<usize> {
        self.layout.row_in_an_answer(asked, byte).or_else(|| {
            let block = the_answer_to(asked, self.blocks())?.number;
            self.text().row_at(Position { block, byte })
        })
    }

    /// Has the window begin at the last row of the text of the block `number`, below the header on the top row.
    pub(crate) fn begin_at_the_end_of(&mut self, number: u64) {
        let text = self.text();
        let lines = text.lines_of_the_block(number);
        let last = lines.and_then(|lines| text.line(lines.end.checked_sub(1)?));
        if let Some(end) = last.map(|line| line.at(line.end())) {
            self.begin_above(end, 1);
        }
    }

    /// Shows what `told` says that the agents at work do. The window begins at the same row as before, so whoever calls
    /// this has to hold what is read.
    pub(crate) fn take_progress(&mut self, told: ProgressTold, colors: &dyn Colors) {
        let layout = std::mem::take(&mut self.layout);
        self.layout = layout.with_progress(told, self.copy.blocks(), colors);
        self.scroll = self.scroll.within(self.layout.total_rows());
        self.held = None;
    }

    /// Whether what `told` says is shown already.
    pub(crate) fn has_the_progress(&self, told: &ProgressTold) -> bool {
        self.layout.has_the_progress(told)
    }

    /// How many rows a person has scrolled the window in all, down less up, as [`Frame::scrolled`] has it.
    ///
    /// [`Frame::scrolled`]: crate::frame::Frame::scrolled
    pub(crate) fn scrolled(&self) -> i64 {
        self.scrolled
    }

    /// Moves the window to `scroll` as a person asked for it, and counts the rows it really moves. Whatever moves the
    /// window because the text or its room changed sets `self.scroll` by itself, and counts nothing.
    fn scroll_to(&mut self, scroll: Scroll) {
        self.scrolled += scroll.top() as i64 - self.scroll.top() as i64;
        self.scroll = scroll;
    }

    /// Finds the matches of `sought` in every block, or takes them away with `None`. From then on a block that
    /// changes is searched again.
    pub(crate) fn look_for(&mut self, sought: Option<Sought>) {
        let layout = std::mem::take(&mut self.layout);
        self.layout = layout.looking_for(sought, self.copy.blocks());
    }

    /// Whether the row of `position` is in the window.
    pub(crate) fn has_in_the_window(&self, position: Position) -> bool {
        let place = self.text().place_of(position);
        place.is_some_and(|place| self.shows_the_line_on(place.row))
    }

    /// Whether some words that an agent still writes are in the window.
    pub(crate) fn has_words_in_the_window(&self) -> bool {
        let mut seen = self.first_row_with_a_line()..self.scroll.top() + self.scroll.rows_shown();
        seen.any(|row| self.layout.place_in_an_answer(row).is_some())
    }

    /// The start of the first row of text in the window, or `None` where there is none in it.
    pub(crate) fn first_text_in_the_window(&self) -> Option<Position> {
        let (position, _) = self.first_row_seen()?;
        self.has_in_the_window(position).then_some(position)
    }

    /// Whether the line on `row` is seen. The first row of the window shows a header in place of the top row, so
    /// only a row below the top one is, or the header itself of a closed block.
    fn shows_the_line_on(&self, row: usize) -> bool {
        row >= self.first_row_with_a_line() && self.scroll.shows(row)
    }

    /// The top row of the window where that is the header of a closed block, which the cursor can be on, and else the one
    /// below: a header is drawn in place of any line on the top row.
    fn first_row_with_a_line(&self) -> usize {
        let top = self.scroll.top();
        if self.text().is_a_header_with_text(top) {
            top
        } else {
            top.saturating_add(1)
        }
    }

    /// What a motion to `target` goes over, with `count` typed before it, `up` and `down` going by `steps`.
    pub(crate) fn ground_for(
        &self,
        target: &Target,
        count: Option<usize>,
        steps: Steps,
    ) -> Ground<'_> {
        Ground {
            text: self.text(),
            count,
            steps,
            half_window: self.scroll_for(target, count).half_height(),
        }
    }

    /// Moves the window as a motion to `target` does of itself: by half a window for the two
    /// half-window targets, and not at all for the others. A count before a half window also sets
    /// how many rows that is from now on.
    pub(crate) fn move_the_window_with(&mut self, target: &Target, count: Option<usize>) {
        self.scroll = self.scroll_for(target, count);
        self.move_the_window(rows_the_window_moves(target, self.scroll.half_height()));
    }

    /// The window as `target` finds it: a count before a half window sets how many rows that is.
    fn scroll_for(&self, target: &Target, count: Option<usize>) -> Scroll {
        match (target, count) {
            (Target::HalfWindowDown | Target::HalfWindowUp, Some(rows)) => {
                self.scroll.with_half_height(rows)
            }
            _ => self.scroll,
        }
    }
}
