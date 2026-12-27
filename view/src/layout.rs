//! The layout of the copy's blocks into rows. Each block's line starts and colour are found once,
//! when the block arrives, so that a frame costs the rows it shows and nothing more.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::colour::colours::{Colour, Colours, Span};
use crate::frame::{Row, Run};
use crate::selections::selection::Covered;
use crate::selections::text::{BlockText, DocumentText, LineStarts, column_after};

/// The layout of every block of the copy, in the copy's order.
#[derive(Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockLayout>,
}

impl DocumentLayout {
    /// The layout of `blocks`. A block with the text of one of `previous_blocks` keeps the layout it had
    /// in `previous`, which is parallel to them, under its own header; every other block is laid out and
    /// coloured anew.
    pub fn after(
        previous_blocks: &[WireBlock],
        previous: DocumentLayout,
        blocks: &[WireBlock],
        colours: &dyn Colours,
    ) -> DocumentLayout {
        let mut kept: Vec<Option<BlockLayout>> = previous.blocks.into_iter().map(Some).collect();
        let blocks = blocks
            .iter()
            .map(|block| {
                let mut previous = previous_blocks.iter();
                let old = previous.position(|old| old == block || is_lost_from(old, block));
                old.and_then(|index| kept.get_mut(index).and_then(Option::take))
                    .map_or_else(
                        || BlockLayout::of(block, colours),
                        |old| old.with_the_header_of(block),
                    )
            })
            .collect();
        DocumentLayout { blocks }
    }

    /// The number of rows of every block together: one header, and a row for each line of a
    /// block whose text is shown.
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

/// The header text, where each line starts, and the colour of one block.
struct BlockLayout {
    header: String,
    /// A block that is not shown has no lines, but for a lost one, which has those it was shown with.
    line_starts: LineStarts,
    spans: Vec<Span>,
}

impl BlockLayout {
    fn of(block: &WireBlock, colours: &dyn Colours) -> BlockLayout {
        let shown = block.state == "shown";
        BlockLayout {
            header: header_text(block),
            line_starts: if shown {
                LineStarts::of(&block.text)
            } else {
                LineStarts::default()
            },
            spans: if shown {
                colours.colour(&block.file, &block.text)
            } else {
                vec![]
            },
        }
    }

    /// This under the header of `block`, which has the same text.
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

/// Whether `block` is `old` once its file is gone. The copy has then left its text as it was, also where
/// `old` had none to show.
fn is_lost_from(old: &WireBlock, block: &WireBlock) -> bool {
    block.state == "lost" && old.number == block.number && old.file == block.file
}

/// `src/platform/adapters/fixed_clock.rs  lines 1-38`, then `  unsaved` and the state when they
/// hold: `  behind`, `  lost` or `  unreadable: <reason>`.
fn header_text(block: &WireBlock) -> String {
    let unsaved = if block.unsaved { "  unsaved" } else { "" };
    let state = match block.state.as_str() {
        "behind" => "  behind".to_string(),
        "lost" => "  lost".to_string(),
        "unreadable" => format!(
            "  unreadable: {}",
            block.reason.as_deref().unwrap_or("it cannot be read")
        ),
        _ => String::new(),
    };
    format!(
        "{}  lines {}-{}{unsaved}{state}",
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
