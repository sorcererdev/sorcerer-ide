//! The layout of the copy's blocks into rows. Each block's line starts and colour are found once,
//! when the block arrives, so that a frame costs the rows it shows and nothing more.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::colour::colours::{Colour, Colours, Span};
use crate::frame::{Row, Run};
use crate::out_of_date::{is_up_to_date, why_out_of_date};
use crate::selections::selection::Covered;
use crate::selections::text::{BlockText, DocumentText, LineStarts, column_after};

/// The layout of every block of the copy, in the copy's order.
#[derive(Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockLayout>,
}

impl DocumentLayout {
    /// The layout of `blocks`. A block that `previous` still lays out (the same number, file and
    /// version, on the same lines and as long, or out of date) keeps its line starts and colour, under
    /// its header made again; every other block is laid out and coloured anew.
    pub fn after(
        previous: DocumentLayout,
        blocks: &[WireBlock],
        colours: &dyn Colours,
    ) -> DocumentLayout {
        let mut previous: Vec<Option<BlockLayout>> =
            previous.blocks.into_iter().map(Some).collect();
        let blocks = blocks
            .iter()
            .map(|block| {
                take_the_layout_of(&mut previous, block)
                    .filter(|old| old.still_fits(block))
                    .map_or_else(
                        || BlockLayout::of(block, colours),
                        |old| old.with_the_header_of(block),
                    )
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
    spans: Vec<Span>,
}

impl BlockLayout {
    /// The layout of a block that nothing is kept for. A text comes only with a block that is up to date.
    fn of(block: &WireBlock, colours: &dyn Colours) -> BlockLayout {
        let has_a_text = is_up_to_date(block);
        BlockLayout {
            from: LaidOutFrom::block(block),
            header: header_text(block),
            line_starts: if has_a_text {
                LineStarts::of(&block.text)
            } else {
                LineStarts::default()
            },
            spans: if has_a_text {
                colours.colour(&block.file, &block.text)
            } else {
                vec![]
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
        !is_up_to_date(block) || (self.has_a_text() && self.from == LaidOutFrom::block(block))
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
                runs: runs_of(&block.text, line.bytes(), &self.spans),
                selected: selected
                    .iter()
                    .filter_map(|bytes| line.columns_in(bytes))
                    .collect(),
            },
        }
    }
}

/// What a block's layout was made from, kept to tell whether it still lays the block out without keeping
/// or comparing the text.
#[derive(PartialEq, Eq)]
struct LaidOutFrom {
    number: u64,
    file: String,
    version: String,
    lines: (usize, usize),
    /// In bytes.
    length: usize,
}

impl LaidOutFrom {
    fn block(block: &WireBlock) -> LaidOutFrom {
        LaidOutFrom {
            number: block.number,
            file: block.file.clone(),
            version: block.version.clone(),
            lines: block.lines,
            length: block.text.len(),
        }
    }
}

/// `src/platform/adapters/fixed_clock.rs  lines 1-38`, then `  unsaved` when it is, and why the text is not
/// that of the file, such as `  lost` or `  unreadable: <reason>`, when it is not.
fn header_text(block: &WireBlock) -> String {
    let unsaved = if block.unsaved { "  unsaved" } else { "" };
    let out_of_date =
        why_out_of_date(block).map_or_else(String::new, |why| format!("  {}", why.header_text()));
    format!(
        "{}  lines {}-{}{unsaved}{out_of_date}",
        block.file, block.lines.0, block.lines.1
    )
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
