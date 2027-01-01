//! The layout of the copy's blocks into rows. Each block's rows, color and matches are found once,
//! when the block arrives, so that a frame costs the rows it shows and nothing more. The color of a long
//! block is found elsewhere and comes later: here it is only owed, and carried over the edits until then.

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::kernel::nesting::Nesting;
use sorcerer_ide::kernel::sought::Sought;
use sorcerer_ide::protocol::messages::WireBlock;

use crate::brought::brought_beside;
use crate::choosing::WHOLE_FILE;
use crate::color::carried::{carried, replaced_stretch};
use crate::color::colors::{Color, Colors, Span};
use crate::effect::ColorsOwed;
use crate::frame::{Row, Run};
use crate::input::Colored;
use crate::local_time::LocalTime;
use crate::out_of_date::{is_up_to_date, why_out_of_date};
use crate::role_header::{is_at_work, is_code, role_text};
use crate::selections::hidden_indent::{FirstLine, HiddenIndent};
use crate::selections::indentation::Level;
use crate::selections::position::Position;
use crate::selections::row_of_text::RowOfText;
use crate::selections::row_starts::{Room, inset_of};
use crate::selections::selection::Covered;
use crate::selections::text::{BlockText, DocumentText, LineStarts, column_after, rows_of_a_block};
use crate::selections::through_the_list::first_line_of;
use crate::to_review::{Margin, MarksOfABlock};

/// The bytes of a block's text from which on it is not colored at once, as a key would wait for that. A
/// shorter text costs little, and is never shown plain first.
const COLORED_AT_ONCE_BELOW: usize = 16 * 1024;

/// What ends the header of a block whose run is folded away.
const FOLDED: &str = "  ▸";

/// How the texts that a layout is made anew for have come. It says whether a block goes on with the
/// indentation it hides and its level: what a person types here never changes them, and any other text has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// They were typed here.
    TypedHere,
    /// With the blocks there are now: one was divided, or two were made one, and nobody changed the text.
    WithTheList,
    /// Somebody else changed them, an undo did, or they were read.
    FromElsewhere,
}

/// The layout of every block of the copy, in the copy's order.
#[derive(Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockLayout>,
    /// What the matches of each block were found for, or `None` where nothing is marked.
    sought: Option<Sought>,
    /// The columns of the window that the lines are broken for. `None` until it has told them: each line then has one
    /// row.
    columns: Option<usize>,
    /// By which a header tells when something was asked or answered.
    time: LocalTime,
}

impl DocumentLayout {
    /// The layout of `blocks`. A block that `previous` still lays out (the same number, file and
    /// version, on the same lines and as long, or out of date) keeps its line starts and color, under
    /// its header made again. The text of every other block is laid out anew. If it is short it is colored
    /// here, and otherwise it is shown in what is left of the colors the block had, and its own are owed
    /// (see [`DocumentLayout::next_colors_owed`]). `arrival` says how the texts that are new have come.
    pub fn after(
        previous: DocumentLayout,
        blocks: &[WireBlock],
        arrival: Arrival,
        colors: &dyn Colors,
    ) -> DocumentLayout {
        let still_in_force: Vec<StillInForce> = blocks
            .iter()
            .map(|block| previous.still_in_force(block, blocks, arrival))
            .collect();
        let (sought, columns, time) = (previous.sought, previous.columns, previous.time);
        let mut previous: Vec<Option<BlockLayout>> =
            previous.blocks.into_iter().map(Some).collect();
        let nesting = nesting_of(blocks);
        let each = blocks.iter().zip(still_in_force).enumerate();
        let laid_out = each.map(|(index, (block, still))| {
            let first_line = first_line_of(block, blocks);
            let layout = match take_the_layout_of(&mut previous, block) {
                Some(old) if old.still_fits(block, first_line) => old,
                old => BlockLayout::of(block, first_line, old, still, colors)
                    .with_the_matches_of(sought.as_ref(), block),
            };
            layout
                .at_depth(nesting.depth(index))
                .in_columns(columns, block)
                .with_the_header_of(block, time)
        });
        DocumentLayout {
            blocks: laid_out.collect(),
            sought,
            columns,
            time,
        }
    }

    /// This with the times in the headers as `time` has them, from the next text on. Without it they are UTC.
    pub(crate) fn with_local_time(self, time: LocalTime) -> DocumentLayout {
        DocumentLayout { time, ..self }
    }

    /// This with the matches of `sought` found in the text of `blocks`, the copy it was made from. Where it is
    /// what was sought before they are there already, and nothing is searched.
    pub fn looking_for(self, sought: Option<Sought>, blocks: &[WireBlock]) -> DocumentLayout {
        if self.sought == sought {
            return self;
        }
        let laid_out = self.blocks.into_iter().zip(blocks);
        DocumentLayout {
            blocks: laid_out
                .map(|(layout, block)| layout.with_the_matches_of(sought.as_ref(), block))
                .collect(),
            sought,
            columns: self.columns,
            time: self.time,
        }
    }

    /// This in a window of so many `columns`, with `blocks` as the copy it was made from. Only where the rows begin is
    /// worked out again: the lines, the colors and the matches are as they were.
    pub fn in_columns(self, columns: usize, blocks: &[WireBlock]) -> DocumentLayout {
        let laid_out = self.blocks.into_iter().zip(blocks);
        DocumentLayout {
            blocks: laid_out
                .map(|(layout, block)| layout.in_columns(Some(columns), block))
                .collect(),
            sought: self.sought,
            columns: Some(columns),
            time: self.time,
        }
    }

    /// What of the indentation of `block`, one of the `blocks` there are now, goes on as
    /// it was: nothing of it in a text from elsewhere, and no hidden one where a line with text does not have it
    /// any more.
    ///
    /// With `    fn a() {}` and `    fn b() {}` in one block that hides four blanks, the block that the second
    /// is divided off as hides four too, and has the level of the two.
    fn still_in_force(
        &self,
        block: &WireBlock,
        blocks: &[WireBlock],
        arrival: Arrival,
    ) -> StillInForce {
        let old = self.blocks.iter().find(|old| old.is_of(block));
        let goes_on_from = match arrival {
            Arrival::TypedHere => old,
            Arrival::WithTheList => match old {
                Some(old) => Some(old).filter(|old| old.from.version == block.version),
                None => self.divided_to_give(block, blocks),
            },
            Arrival::FromElsewhere => None,
        };
        let goes_on_from = goes_on_from.filter(|old| old.has_a_text());
        goes_on_from.map_or_else(StillInForce::default, |old| StillInForce {
            hidden: old
                .hidden
                .still_in(&block.text, first_line_of(block, blocks)),
            level: Some(old.level),
        })
    }

    /// The layout of the block that `block`, a new one among `blocks`, was divided off: it had the first line of
    /// it, and has it no more. A block of the whole file, beside which a person adds one of its functions, has
    /// that still, and gave nothing. Nor did a block that is not here any more, as one that is divided stays: a whole file
    /// goes when the blocks that it took the place of come back.
    fn divided_to_give(&self, block: &WireBlock, blocks: &[WireBlock]) -> Option<&BlockLayout> {
        let first_line = block.lines.0;
        let has_it = |lines: (usize, usize)| (lines.0..=lines.1).contains(&first_line);
        let is_here_without_it = |old: &BlockLayout| {
            let now = blocks.iter().find(|now| old.is_of(now));
            now.is_some_and(|now| !has_it(now.lines))
        };
        self.blocks.iter().find(|old| {
            old.from.file == block.file && has_it(old.from.lines) && is_here_without_it(old)
        })
    }

    /// The number of rows of every block together: one header, and the rows of each line of the
    /// text that this window has of it.
    pub fn total_rows(&self) -> usize {
        let each_with_its_gap: usize = self.blocks.iter().map(BlockLayout::row_count).sum();
        // No block follows the last, so it has no gap.
        each_with_its_gap.saturating_sub(1)
    }

    /// `count` rows from row `top` on, or fewer at the end. `blocks` is the copy this layout was
    /// made from, and `covered` is what the selections cover, for each row to say which of its
    /// columns are selected. The matches are those of [`DocumentLayout::looking_for`], and the one that
    /// `cursor` is in is told from the others.
    pub fn rows(
        &self,
        blocks: &[WireBlock],
        top: usize,
        count: usize,
        covered: &[Covered],
        cursor: Option<Position>,
    ) -> Vec<Row> {
        let text = self.text(blocks);
        let below_the_top = top.saturating_add(1)..top.saturating_add(count).min(self.total_rows());
        let mut rows = Vec::new();
        let mut first_row_of_block = 0;
        for (index, (block, layout)) in blocks.iter().zip(&self.blocks).enumerate() {
            let end = first_row_of_block + layout.row_count();
            let cursor = cursor.filter(|cursor| cursor.block == block.number);
            if (first_row_of_block..end).contains(&top) {
                rows.push(layout.header_row(block, self.columns, cursor.is_some()));
            }
            let wanted = below_the_top.start.max(first_row_of_block)..below_the_top.end.min(end);
            if !wanted.is_empty() {
                let selected = covered
                    .iter()
                    .map(|covered| text.bytes_between(covered.start, covered.end, index));
                let on_it = OnTheBlock {
                    selected: selected.collect(),
                    cursor: cursor.map(|cursor| cursor.byte),
                    marks: layout.marks_of(block, blocks),
                    columns: self.columns,
                };
                rows.extend(wanted.map(|row| layout.row(block, row - first_row_of_block, &on_it)));
            }
            first_row_of_block = end;
        }
        rows.truncate(count);
        rows
    }

    /// The text of `blocks`, the copy this layout was made from, for a motion to move in.
    pub fn text<'a>(&'a self, blocks: &'a [WireBlock]) -> DocumentText<'a> {
        DocumentText::of(
            blocks
                .iter()
                .zip(&self.blocks)
                .map(|(block, layout)| BlockText {
                    number: block.number,
                    text: &block.text,
                    line_starts: &layout.line_starts,
                    hidden: &layout.hidden,
                    level: layout.level,
                    first_line_in_file: block.lines.0,
                    matches: &layout.matches,
                    marks: layout.marks_of(block, blocks),
                }),
        )
    }

    /// The colors that the first of the blocks is owed that were not asked for yet. Asked again, it gives
    /// those of the next such block. They are always of the text that the block has now, so of two edits only
    /// the last is asked for.
    pub fn next_colors_owed(&mut self) -> Option<ColorsOwed> {
        self.blocks
            .iter_mut()
            .find_map(BlockLayout::take_the_colors_owed)
    }

    /// Shows a block in the colors that were worked out for it, if they are of its text: if its file still
    /// has the name, and the block the version and the lines, that they were asked for.
    pub fn take_colors(&mut self, colored: Colored) {
        let is_of_them = |layout: &&mut BlockLayout| layout.from.is_the_text_of(&colored);
        if let Some(layout) = self.blocks.iter_mut().find(is_of_them) {
            layout.colors.take_the_answer(colored.spans);
        }
    }
}

/// How deep each of `blocks` is below others. One with no role is under none.
pub(crate) fn nesting_of(blocks: &[WireBlock]) -> Nesting {
    let depth = |block: &WireBlock| block.role.as_ref().map_or(0, |role| role.depth);
    Nesting::of(blocks.iter().map(depth))
}

/// The layout among `previous` of the block that `block` is, taken out of it.
fn take_the_layout_of(
    previous: &mut [Option<BlockLayout>],
    block: &WireBlock,
) -> Option<BlockLayout> {
    let of_the_block =
        |old: &&mut Option<BlockLayout>| old.as_ref().is_some_and(|old| old.is_of(block));
    previous
        .iter_mut()
        .find(of_the_block)
        .and_then(Option::take)
}

/// What of a block's indentation goes on as it was, though its text is another. `None` is to be found in that text.
#[derive(Default)]
struct StillInForce {
    hidden: Option<HiddenIndent>,
    level: Option<Level>,
}

/// What the rows of one block show of the selections, in bytes of its text, and what is to review in it.
struct OnTheBlock<'a> {
    selected: Vec<Range<usize>>,
    /// The first head, when it is in the block.
    cursor: Option<usize>,
    marks: MarksOfABlock<'a>,
    /// Those of the window, once it has told them: a header ends at the last.
    columns: Option<usize>,
}

/// The header text, where each line and each row starts, and the color of one block.
struct BlockLayout {
    from: LaidOutFrom,
    header: String,
    /// How many blocks it is under, one below the other.
    depth: usize,
    /// None for a block that this window never had a text of. An empty text has one line.
    line_starts: LineStarts,
    /// What is not drawn of each line.
    hidden: HiddenIndent,
    /// One level of its indentation.
    level: Level,
    colors: ShownColors,
    /// The drawn bytes that match what is looked for, in the text and what is hidden of it as they are now.
    matches: Vec<Range<usize>>,
}

impl BlockLayout {
    /// The layout of a block whose text is not the one laid out before. `before` is the layout it had, which
    /// has the colors that it was shown in, and the indentation it hides where the new text has no line to tell
    /// one by. It is `None` for a block that is new. `still` is what of the indentation the block goes on
    /// with. A text comes only with a block that is up to date.
    fn of(
        block: &WireBlock,
        first_line: FirstLine,
        before: Option<BlockLayout>,
        still: StillInForce,
        colors: &dyn Colors,
    ) -> BlockLayout {
        let had_a_text = before.as_ref().is_some_and(BlockLayout::has_a_text);
        let level_before = before.as_ref().map(|before| before.level);
        let (hidden, shown) = before
            .map(|before| (before.hidden, before.colors))
            .unwrap_or_default();
        if !is_up_to_date(block) {
            return BlockLayout {
                from: LaidOutFrom::of(block),
                header: String::new(),
                depth: 0,
                line_starts: LineStarts::default(),
                level: level_before.unwrap_or_else(|| Level::of("", &hidden, &block.file)),
                hidden,
                colors: shown,
                matches: Vec::new(),
            };
        }
        let hidden_before = had_a_text.then_some(&hidden);
        let hidden = still
            .hidden
            .unwrap_or_else(|| HiddenIndent::of(&block.text, first_line, hidden_before));
        BlockLayout {
            from: LaidOutFrom::of(block),
            header: String::new(),
            depth: 0,
            line_starts: LineStarts::of(&block.text),
            level: still
                .level
                .unwrap_or_else(|| Level::of(&block.text, &hidden, &block.file)),
            hidden,
            colors: shown.of_the_next_text(block, colors),
            matches: Vec::new(),
        }
    }

    /// Whether this is the layout of `block`, of its text now or of an earlier one.
    fn is_of(&self, block: &WireBlock) -> bool {
        self.from.number == block.number && self.from.file == block.file
    }

    /// Whether this, a layout of `block`, still lays out its text. A block that is out of date keeps
    /// the text it had. One that is up to date has the text this was made from when it is at the same
    /// version, on the same lines and as long: a core that is started again may use a number anew for
    /// another part of the same file.
    fn still_fits(&self, block: &WireBlock, first_line: FirstLine) -> bool {
        let is_of_its_text = self.has_a_text() && self.from == LaidOutFrom::of(block);
        !is_up_to_date(block) || (is_of_its_text && self.hidden.first_line() == first_line)
    }

    /// Whether this window had a text of the block to lay out.
    fn has_a_text(&self) -> bool {
        self.line_starts.count() > 0
    }

    /// This under the header of `block`, whose text this still lays out.
    fn with_the_header_of(self, block: &WireBlock, time: LocalTime) -> BlockLayout {
        BlockLayout {
            header: header_text(block, time),
            ..self
        }
    }

    /// This with the lines of `block`, whose text it lays out, broken into rows for a window of so many `columns`, or
    /// each on one row while no width is known.
    fn in_columns(self, columns: Option<usize>, block: &WireBlock) -> BlockLayout {
        let of_the_window = columns.map_or(Room::default(), |columns| {
            Room::in_a_window(columns, &block.file)
        });
        let room = of_the_window.further_in_by(inset_of(self.depth, columns));
        if self.line_starts.rows().room() == room {
            return self;
        }
        BlockLayout {
            line_starts: self.line_starts.wrapped(&block.text, &self.hidden, room),
            ..self
        }
    }

    /// This as the layout of a block that is so deep below others. Its lines are to be broken for that by
    /// [`BlockLayout::in_columns`].
    fn at_depth(self, depth: usize) -> BlockLayout {
        BlockLayout { depth, ..self }
    }

    /// This with the matches of `sought` in `block`, whose text it lays out, or with none where nothing is sought.
    fn with_the_matches_of(self, sought: Option<&Sought>, block: &WireBlock) -> BlockLayout {
        let matches = sought.map_or_else(Vec::new, |sought| self.matches_of(sought, block));
        BlockLayout { matches, ..self }
    }

    /// The matches on each line as it is in the file, where the core looks too, and of each what is drawn. With four
    /// blanks hidden, ` fn` in `    fn now` is marked as `fn`, and a match in the blanks alone is none.
    fn matches_of(&self, sought: &Sought, block: &WireBlock) -> Vec<Range<usize>> {
        (0..self.line_starts.count())
            .filter_map(|index| {
                self.line_starts
                    .line(block.number, &block.text, index, &self.hidden)
            })
            .flat_map(|line| {
                let in_the_file = line.bytes();
                sought
                    .stretches_in(&block.text[in_the_file.clone()])
                    .map(move |found| {
                        in_the_file.start + found.start..in_the_file.start + found.end
                    })
                    .map(move |found| found.start.max(line.edge())..found.end)
                    .filter(|drawn| !drawn.is_empty())
            })
            .collect()
    }

    /// The colors to ask for, when some are due: those of the block's text now. They are due no more after
    /// this.
    fn take_the_colors_owed(&mut self) -> Option<ColorsOwed> {
        self.colors.take_what_is_due().then(|| ColorsOwed {
            block: self.from.number,
            version: self.from.version.clone(),
            file: self.from.file.clone(),
            lines: self.from.lines,
            text: self.colors.text.to_string(),
        })
    }

    fn row_count(&self) -> usize {
        rows_of_a_block(self.line_starts.rows().count())
    }

    /// What is to review in `block`, whose text this lays out and which is one of `blocks`.
    fn marks_of<'a>(&self, block: &'a WireBlock, blocks: &[WireBlock]) -> MarksOfABlock<'a> {
        MarksOfABlock::of(block, self.line_starts.count(), blocks)
    }

    /// Row 0 is the header, and row `n` the `n`th row of the block's text, counted from 1. `on_it` is what the row
    /// shows of the selections.
    fn row(&self, block: &WireBlock, row: usize, on_it: &OnTheBlock) -> Row {
        let Some(index) = row.checked_sub(1) else {
            return self.header_row(block, on_it.columns, on_it.cursor.is_some());
        };
        let row = self
            .line_starts
            .row(block.number, &block.text, index, &self.hidden);
        let Some(row) = row else {
            return Row::Gap;
        };
        let matches = self.matches_in(row.bytes());
        // Each match is what is drawn of it and touches the row, so each has its columns.
        let found = row.columns_of(matches);
        let has_the_cursor =
            |found: &Range<usize>| on_it.cursor.is_some_and(|byte| found.contains(&byte));
        let here = matches.iter().position(has_the_cursor);
        let line = block.lines.0 + self.line_starts.index_of(row.start()).unwrap_or(0);
        Row::Line {
            line,
            margin: margin_on(&row, on_it.marks.margin_of(line)),
            runs: runs_of(&row, &block.text, &self.colors.spans),
            selected: row.columns_of(&on_it.selected),
            found_here: here.and_then(|index| found.get(index).cloned()),
            found,
        }
    }

    /// The matches that have some of `bytes`, which are those of a row. One that goes on in the next row is in both.
    fn matches_in(&self, bytes: Range<usize>) -> &[Range<usize>] {
        let matches = &self.matches;
        let first = matches.partition_point(|found| found.end <= bytes.start);
        let past_the_last = matches.partition_point(|found| found.start < bytes.end);
        &matches[first..past_the_last]
    }

    /// The header of `block`, which this lays out, in a window of so many `columns`.
    fn header_row(&self, block: &WireBlock, columns: Option<usize>, has_the_cursor: bool) -> Row {
        let inset = " ".repeat(inset_of(self.depth, columns));
        let text = format!("{inset}{}", self.header);
        let brought = block.brought.as_deref();
        let has_a_star = block.role.as_deref().is_some_and(is_at_work);
        Row::Header {
            brought: brought.and_then(|brought| brought_beside(&text, brought, columns)),
            text,
            star: has_a_star.then_some(inset.len()),
            has_the_cursor,
        }
    }
}

/// What a block's layout was made from, kept to tell, without comparing the text, whether it still lays
/// the block out and whether an answer for colors is of its text.
#[derive(PartialEq, Eq)]
struct LaidOutFrom {
    number: u64,
    file: String,
    version: String,
    lines: (usize, usize),
    /// In bytes. With all of the above the same, the text is the same but for one case: a block whose
    /// lines were all deleted has no text, and gives the number of the line where they were, as a block of
    /// what stands on that line now does. A core that is started again may give its number to that one.
    length: usize,
}

impl LaidOutFrom {
    fn of(block: &WireBlock) -> LaidOutFrom {
        LaidOutFrom {
            number: block.number,
            file: block.file.clone(),
            version: block.version.clone(),
            lines: block.lines,
            length: block.text.len(),
        }
    }

    /// Whether `colored` is of the text this was made from: the same block of the same file, at the same
    /// version and on the same lines.
    fn is_the_text_of(&self, colored: &Colored) -> bool {
        self.number == colored.block
            && self.file == colored.file
            && self.version == colored.version
            && self.lines == colored.lines
    }
}

/// The colors that a block is shown in, and whether those of its text are still to be asked for.
///
/// The spans are always in the text of the block now: they are carried over each edit, from one text to the
/// next. So two edits far from each other leave the colors between them.
///
/// The default is that of a block with no text yet. From there a new block is one more edit: its whole text is
/// put into an empty one.
#[derive(Default)]
struct ShownColors {
    text: Arc<str>,
    /// In `text`, in order and apart.
    spans: Vec<Span>,
    asking: Asking,
}

/// Whether the colors of a block's text are to be asked for.
#[derive(Default)]
enum Asking {
    /// They were asked for, or are not needed.
    #[default]
    Done,
    /// They are, by the next effect.
    Due,
}

impl ShownColors {
    /// The colors of the text that `block` has now, which goes on from these. A short text is colored at
    /// once. A long one is shown in what is left of these, and its own colors are to be asked for.
    fn of_the_next_text(self, block: &WireBlock, colors: &dyn Colors) -> ShownColors {
        let text = Arc::from(block.text.as_str());
        if !is_long(&text) {
            return ShownColors {
                spans: colors.color(&block.file, &text),
                text,
                asking: Asking::Done,
            };
        }
        let (replaced, new_length) = replaced_stretch(&self.text, &text);
        ShownColors {
            spans: carried(&self.spans, replaced, new_length),
            text,
            asking: Asking::Due,
        }
    }

    /// Takes the answer for the text that is shown. A short text has its colors, and nobody was asked for
    /// them. Spans that do not fit the text are dropped, so that no colorer can have a paint cut a
    /// character.
    fn take_the_answer(&mut self, spans: Vec<Span>) {
        if is_long(&self.text) && fit(&spans, &self.text) {
            self.spans = spans;
        }
    }

    /// Whether the colors are to be asked for. They are not any more after this.
    fn take_what_is_due(&mut self) -> bool {
        matches!(std::mem::take(&mut self.asking), Asking::Due)
    }
}

/// Whether `text` is colored away from the keys: one of 16 KiB is, and one a byte shorter is not.
fn is_long(text: &str) -> bool {
    text.len() >= COLORED_AT_ONCE_BELOW
}

/// Whether `spans` are of `text`: in order, apart, and each of whole characters of it.
fn fit(spans: &[Span], text: &str) -> bool {
    let is_in_the_text = |span: &Span| text.get(span.bytes.clone()).is_some();
    let are_apart = |pair: &[Span]| pair[0].bytes.end <= pair[1].bytes.start;
    spans.iter().all(is_in_the_text) && spans.windows(2).all(are_apart)
}

/// `src/platform/adapters/fixed_clock.rs  lines 1-38`, then `  unsaved` when it is, and why the text is not
/// that of the file, such as `  lost` or `  unreadable: <reason>`, when it is not. After that comes its label. A block with a
/// role has that in place of its file and lines (see `role_text`, and `code_text` for code), and one that is folded ends
/// with `  ▸`.
fn header_text(block: &WireBlock, time: LocalTime) -> String {
    let unsaved = if block.unsaved { "  unsaved" } else { "" };
    let shows_its_label = block.role.as_ref().is_some_and(|role| is_code(role));
    let out_of_date = why_out_of_date(block).map_or_else(String::new, |why| {
        let label = if shows_its_label {
            String::new()
        } else {
            label_text(block)
        };
        format!("  {}{label}", why.header_text())
    });
    let what = match &block.role {
        Some(role) if is_code(role) => code_text(block),
        Some(role) => role_text(role, time),
        None => format!("{}  lines {}-{}", block.file, block.lines.0, block.lines.1),
    };
    let is_folded = block.role.as_ref().is_some_and(|role| role.folded);
    let folded = if is_folded { FOLDED } else { "" };
    format!("{what}{unsaved}{out_of_date}{folded}")
}

/// What code among the notes is: `code  src/clock.rs  fn now(&self) -> SystemTime {`, and `code  src/clock.rs` for a whole
/// file.
fn code_text(block: &WireBlock) -> String {
    if block.kind == WHOLE_FILE {
        format!("code  {}", block.file)
    } else {
        format!("code  {}  {}", block.file, block.first_line)
    }
}

/// What a header tells a block by that may have no text to tell it by: two spaces, its kind and its first line,
/// such as `  function_item fn now(&self) -> SystemTime {`. Nothing for a whole file, which its path tells.
fn label_text(block: &WireBlock) -> String {
    if block.kind == WHOLE_FILE {
        String::new()
    } else {
        format!("  {} {}", block.kind, block.first_line)
    }
}

/// `margin`, which stands before a line, as it stands before one `row` of it. The bar is on every row, and a stroke on
/// the row that is next to where the lines were.
fn margin_on(row: &RowOfText, margin: Margin) -> Margin {
    match margin {
        Margin::TakenOutAbove if !row.is_first() => Margin::Nothing,
        Margin::TakenOutBelow if !row.is_last() => Margin::Nothing,
        margin => margin,
    }
}

/// The runs of `row`, cut where the color changes, with tabs as spaces. First come the blanks it hangs by, if any,
/// and those before them where its block is under another. Neither are text.
fn runs_of(row: &RowOfText, text: &str, spans: &[Span]) -> Vec<Run> {
    // The stops of a tab are those of the text, wherever the block is drawn.
    let mut column = row.hang();
    let blanks = row.inset() + column;
    let blanks = (blanks > 0).then(|| Run {
        text: " ".repeat(blanks),
        color: Color::Plain,
    });
    let pieces = pieces_of(row.bytes(), spans).into_iter();
    let of_the_text = pieces.map(|(piece, color)| Run {
        text: spaced_tabs(&text[piece], &mut column),
        color,
    });
    blanks.into_iter().chain(of_the_text).collect()
}

/// `range` cut into stretches of one color: the spans that touch it, with `Plain` between them.
fn pieces_of(range: Range<usize>, spans: &[Span]) -> Vec<(Range<usize>, Color)> {
    let first = spans.partition_point(|span| span.bytes.end <= range.start);
    let mut pieces = Vec::new();
    let mut cursor = range.start;
    for span in spans[first..]
        .iter()
        .take_while(|span| span.bytes.start < range.end)
    {
        let start = span.bytes.start.max(cursor);
        let end = span.bytes.end.min(range.end);
        if start >= end {
            continue;
        }
        if cursor < start {
            pieces.push((cursor..start, Color::Plain));
        }
        pieces.push((start..end, span.color));
        cursor = end;
    }
    if cursor < range.end {
        pieces.push((cursor..range.end, Color::Plain));
    }
    pieces
}

/// `piece` with each tab turned into the spaces up to the next stop of 4 columns, `column` being
/// where the piece starts and then where it ends: `a\tb` gives `a   b`.
fn spaced_tabs(piece: &str, column: &mut usize) -> String {
    let mut drawn = String::new();
    for character in piece.chars() {
        let next = column_after(*column, character);
        if character == '\t' {
            drawn.extend(std::iter::repeat_n(' ', next - *column));
        } else {
            drawn.push(character);
        }
        *column = next;
    }
    drawn
}
