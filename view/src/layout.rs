//! The layout of the copy's blocks into rows. Each block's line starts and colour are found once,
//! when the block arrives, so that a frame costs the rows it shows and nothing more. The colour of a long
//! block is found elsewhere and comes later: here it is only owed, and carried over the edits until then.

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::choosing::WHOLE_FILE;
use crate::colour::carried::{carried, replaced_stretch};
use crate::colour::colours::{Colour, Colours, Span};
use crate::effect::ColoursOwed;
use crate::frame::{Row, Run};
use crate::input::Coloured;
use crate::out_of_date::{is_up_to_date, why_out_of_date};
use crate::selections::selection::Covered;
use crate::selections::text::{BlockText, DocumentText, LineStarts, column_after};

/// The bytes of a block's text from which on it is not coloured at once, as a key would wait for that. A
/// shorter text costs little, and is never shown plain first.
const COLOURED_AT_ONCE_BELOW: usize = 16 * 1024;

/// The layout of every block of the copy, in the copy's order.
#[derive(Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockLayout>,
}

impl DocumentLayout {
    /// The layout of `blocks`. A block that `previous` still lays out (the same number, file and
    /// version, on the same lines and as long, or out of date) keeps its line starts and colour, under
    /// its header made again. The text of every other block is laid out anew. If it is short it is coloured
    /// here, and otherwise it is shown in what is left of the colours the block had, and its own are owed
    /// (see [`DocumentLayout::next_colours_owed`]).
    pub fn after(
        previous: DocumentLayout,
        blocks: &[WireBlock],
        colours: &dyn Colours,
    ) -> DocumentLayout {
        let mut previous: Vec<Option<BlockLayout>> =
            previous.blocks.into_iter().map(Some).collect();
        let blocks = blocks
            .iter()
            .map(|block| match take_the_layout_of(&mut previous, block) {
                Some(old) if old.still_fits(block) => old.with_the_header_of(block),
                Some(old) => BlockLayout::of(block, old.colours, colours),
                None => BlockLayout::of(block, ShownColours::default(), colours),
            })
            .collect();
        DocumentLayout { blocks }
    }

    /// The number of rows of every block together: one header, and a row for each line of the
    /// text that this window has of it.
    pub fn total_rows(&self) -> usize {
        self.blocks.iter().map(BlockLayout::row_count).sum()
    }

    /// `count` rows from row `top` on, or fewer at the end. `blocks` is the copy this layout was
    /// made from, and `covered` is what the selections cover, for each row to say which of its
    /// columns are selected.
    pub fn rows(
        &self,
        blocks: &[WireBlock],
        top: usize,
        count: usize,
        covered: &[Covered],
    ) -> Vec<Row> {
        let text = self.text(blocks);
        let mut rows = Vec::new();
        let mut first_row_of_block = 0;
        for (index, (block, layout)) in blocks.iter().zip(&self.blocks).enumerate() {
            let end = first_row_of_block + layout.row_count();
            let wanted = top.max(first_row_of_block)..top.saturating_add(count).min(end);
            if !wanted.is_empty() {
                let selected: Vec<Range<usize>> = covered
                    .iter()
                    .map(|covered| text.bytes_between(covered.start, covered.end, index))
                    .collect();
                rows.extend(
                    wanted.map(|row| layout.row(block, row - first_row_of_block, &selected)),
                );
            }
            first_row_of_block = end;
        }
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
                    first_line_in_file: block.lines.0,
                }),
        )
    }

    /// The colours that the first of the blocks is owed that were not asked for yet. Asked again, it gives
    /// those of the next such block. They are always of the text that the block has now, so of two edits only
    /// the last is asked for.
    pub fn next_colours_owed(&mut self) -> Option<ColoursOwed> {
        self.blocks
            .iter_mut()
            .find_map(BlockLayout::take_the_colours_owed)
    }

    /// Shows a block in the colours that were worked out for it, if they are of its text: if its file still
    /// has the name, and the block the version and the lines, that they were asked for.
    pub fn take_colours(&mut self, coloured: Coloured) {
        let is_of_them = |layout: &&mut BlockLayout| layout.from.is_the_text_of(&coloured);
        if let Some(layout) = self.blocks.iter_mut().find(is_of_them) {
            layout.colours.take_the_answer(coloured.spans);
        }
    }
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

/// The header text, where each line starts, and the colour of one block.
struct BlockLayout {
    from: LaidOutFrom,
    header: String,
    /// None for a block that this window never had a text of. An empty text has one line.
    line_starts: LineStarts,
    colours: ShownColours,
}

impl BlockLayout {
    /// The layout of a block whose text is not the one laid out before. `before` is the colours that it was
    /// shown in, the default for a block that is new. A text comes only with a block that is up to date.
    fn of(block: &WireBlock, before: ShownColours, colours: &dyn Colours) -> BlockLayout {
        let has_a_text = is_up_to_date(block);
        BlockLayout {
            from: LaidOutFrom::of(block),
            header: header_text(block),
            line_starts: if has_a_text {
                LineStarts::of(&block.text)
            } else {
                LineStarts::default()
            },
            colours: if has_a_text {
                before.of_the_next_text(block, colours)
            } else {
                before
            },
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
    fn still_fits(&self, block: &WireBlock) -> bool {
        !is_up_to_date(block) || (self.has_a_text() && self.from == LaidOutFrom::of(block))
    }

    /// Whether this window had a text of the block to lay out.
    fn has_a_text(&self) -> bool {
        self.line_starts.count() > 0
    }

    /// This under the header of `block`, whose text this still lays out.
    fn with_the_header_of(self, block: &WireBlock) -> BlockLayout {
        BlockLayout {
            header: header_text(block),
            ..self
        }
    }

    /// The colours to ask for, when some are due: those of the block's text now. They are due no more after
    /// this.
    fn take_the_colours_owed(&mut self) -> Option<ColoursOwed> {
        self.colours.take_what_is_due().then(|| ColoursOwed {
            block: self.from.number,
            version: self.from.version.clone(),
            file: self.from.file.clone(),
            lines: self.from.lines,
            text: self.colours.text.to_string(),
        })
    }

    fn row_count(&self) -> usize {
        1 + self.line_starts.count()
    }

    /// Row 0 is the header; row `n` is the block's line `n`, counted from 1. `selected` is the
    /// stretches of the block's bytes that are selected.
    fn row(&self, block: &WireBlock, row: usize, selected: &[Range<usize>]) -> Row {
        let line = row
            .checked_sub(1)
            .and_then(|index| self.line_starts.line(block.number, &block.text, index));
        match line {
            None => Row::Header {
                text: self.header.clone(),
            },
            Some(line) => Row::Line {
                line: block.lines.0 + row - 1,
                runs: runs_of(&block.text, line.bytes(), &self.colours.spans),
                selected: selected
                    .iter()
                    .filter_map(|bytes| line.columns_in(bytes))
                    .collect(),
            },
        }
    }
}

/// What a block's layout was made from, kept to tell, without comparing the text, whether it still lays
/// the block out and whether an answer for colours is of its text.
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

    /// Whether `coloured` is of the text this was made from: the same block of the same file, at the same
    /// version and on the same lines.
    fn is_the_text_of(&self, coloured: &Coloured) -> bool {
        self.number == coloured.block
            && self.file == coloured.file
            && self.version == coloured.version
            && self.lines == coloured.lines
    }
}

/// The colours that a block is shown in, and whether those of its text are still to be asked for.
///
/// The spans are always in the text of the block now: they are carried over each edit, from one text to the
/// next. So two edits far from each other leave the colours between them.
///
/// The default is that of a block with no text yet. From there a new block is one more edit: its whole text is
/// put into an empty one.
#[derive(Default)]
struct ShownColours {
    text: Arc<str>,
    /// In `text`, in order and apart.
    spans: Vec<Span>,
    asking: Asking,
}

/// Whether the colours of a block's text are to be asked for.
#[derive(Default)]
enum Asking {
    /// They were asked for, or are not needed.
    #[default]
    Done,
    /// They are, by the next effect.
    Due,
}

impl ShownColours {
    /// The colours of the text that `block` has now, which goes on from these. A short text is coloured at
    /// once. A long one is shown in what is left of these, and its own colours are to be asked for.
    fn of_the_next_text(self, block: &WireBlock, colours: &dyn Colours) -> ShownColours {
        let text = Arc::from(block.text.as_str());
        if !is_long(&text) {
            return ShownColours {
                spans: colours.colour(&block.file, &text),
                text,
                asking: Asking::Done,
            };
        }
        let (replaced, new_length) = replaced_stretch(&self.text, &text);
        ShownColours {
            spans: carried(&self.spans, replaced, new_length),
            text,
            asking: Asking::Due,
        }
    }

    /// Takes the answer for the text that is shown. A short text has its colours, and nobody was asked for
    /// them. Spans that do not fit the text are dropped, so that no colourer can have a paint cut a
    /// character.
    fn take_the_answer(&mut self, spans: Vec<Span>) {
        if is_long(&self.text) && fit(&spans, &self.text) {
            self.spans = spans;
        }
    }

    /// Whether the colours are to be asked for. They are not any more after this.
    fn take_what_is_due(&mut self) -> bool {
        matches!(std::mem::take(&mut self.asking), Asking::Due)
    }
}

/// Whether `text` is coloured away from the keys: one of 16 KiB is, and one a byte shorter is not.
fn is_long(text: &str) -> bool {
    text.len() >= COLOURED_AT_ONCE_BELOW
}

/// Whether `spans` are of `text`: in order, apart, and each of whole characters of it.
fn fit(spans: &[Span], text: &str) -> bool {
    let is_in_the_text = |span: &Span| text.get(span.bytes.clone()).is_some();
    let are_apart = |pair: &[Span]| pair[0].bytes.end <= pair[1].bytes.start;
    spans.iter().all(is_in_the_text) && spans.windows(2).all(are_apart)
}

/// `src/platform/adapters/fixed_clock.rs  lines 1-38`, then `  unsaved` when it is, and why the text is not
/// that of the file, such as `  lost` or `  unreadable: <reason>`, when it is not. After that comes its label.
fn header_text(block: &WireBlock) -> String {
    let unsaved = if block.unsaved { "  unsaved" } else { "" };
    let out_of_date = why_out_of_date(block).map_or_else(String::new, |why| {
        format!("  {}{}", why.header_text(), label_text(block))
    });
    format!(
        "{}  lines {}-{}{unsaved}{out_of_date}",
        block.file, block.lines.0, block.lines.1
    )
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

/// The runs of the line at `range`, cut where the colour changes, with tabs as spaces.
fn runs_of(text: &str, range: Range<usize>, spans: &[Span]) -> Vec<Run> {
    let mut column = 0;
    pieces_of(range, spans)
        .into_iter()
        .map(|(piece, colour)| Run {
            text: spaced_tabs(&text[piece], &mut column),
            colour,
        })
        .collect()
}

/// `range` cut into stretches of one colour: the spans that touch it, with `Plain` between them.
fn pieces_of(range: Range<usize>, spans: &[Span]) -> Vec<(Range<usize>, Colour)> {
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
            pieces.push((cursor..start, Colour::Plain));
        }
        pieces.push((start..end, span.colour));
        cursor = end;
    }
    if cursor < range.end {
        pieces.push((cursor..range.end, Colour::Plain));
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
