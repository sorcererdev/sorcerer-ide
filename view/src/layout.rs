//! The layout of the copy's blocks into rows. Each block's line starts and colour are found once,
//! when the block arrives, so that a frame costs the rows it shows and nothing more.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::colour::colours::{Colour, Colours, Span};
use crate::frame::{Row, Run};
use crate::selections::position::Position;

/// How many columns a tab stop is apart.
const TAB_WIDTH: usize = 4;

/// The layout of every block of the copy, in the copy's order.
#[derive(Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockLayout>,
}

impl DocumentLayout {
    /// The layout of `blocks`. A block equal to one of `previous_blocks` keeps the layout it had
    /// in `previous`, which is parallel to them; every other block is laid out and coloured anew.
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
                let old = previous_blocks.iter().position(|old| old == block);
                old.and_then(|index| kept.get_mut(index).and_then(Option::take))
                    .unwrap_or_else(|| BlockLayout::of(block, colours))
            })
            .collect();
        DocumentLayout { blocks }
    }

    /// The number of rows of every block together: one header, and a row for each line of a
    /// shown block.
    pub fn total_rows(&self) -> usize {
        self.blocks.iter().map(BlockLayout::row_count).sum()
    }

    /// `count` rows from row `top` on, or fewer at the end. `blocks` is the copy this layout was
    /// made from.
    pub fn rows(&self, blocks: &[WireBlock], top: usize, count: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut first_row_of_block = 0;
        for (block, layout) in blocks.iter().zip(&self.blocks) {
            let end = first_row_of_block + layout.row_count();
            let wanted = top.max(first_row_of_block)..top.saturating_add(count).min(end);
            for row in wanted {
                rows.push(layout.row(block, row - first_row_of_block));
            }
            first_row_of_block = end;
        }
        rows
    }

    /// The start of the first block that has text; `None` when no block has any.
    pub fn first_position(&self, blocks: &[WireBlock]) -> Option<Position> {
        self.placed(blocks)
            .find(|(_, _, layout)| !layout.line_starts.is_empty())
            .map(|(_, block, _)| Position {
                block: block.number,
                byte: 0,
            })
    }

    /// Where `position` is drawn. In version A of `fixed_clock.rs`, alone in the document, byte
    /// 1033 is at row 36, column 13. `None` when no row shows it.
    pub fn place_of(&self, blocks: &[WireBlock], position: Position) -> Option<Place> {
        let (first_row, block, layout) = self
            .placed(blocks)
            .find(|(_, block, _)| block.number == position.block)?;
        let within_the_block = layout.place_of(block, position.byte)?;
        Some(Place {
            row: first_row + within_the_block.row,
            ..within_the_block
        })
    }

    /// The position drawn at `place`, or the end of its line when the line is shorter. `None` on a
    /// header row and past the last row.
    pub fn position_at(&self, blocks: &[WireBlock], place: Place) -> Option<Position> {
        let (first_row, block, layout) = self.placed(blocks).find(|(first_row, _, layout)| {
            (*first_row..first_row + layout.row_count()).contains(&place.row)
        })?;
        let within_the_block = Place {
            row: place.row - first_row,
            ..place
        };
        let byte = layout.byte_at(block, within_the_block)?;
        Some(Position {
            block: block.number,
            byte,
        })
    }

    /// Each block with its layout and the row its header is on.
    fn placed<'a>(
        &'a self,
        blocks: &'a [WireBlock],
    ) -> impl Iterator<Item = (usize, &'a WireBlock, &'a BlockLayout)> {
        blocks
            .iter()
            .zip(&self.blocks)
            .scan(0, |next_row, (block, layout)| {
                let first_row = *next_row;
                *next_row += layout.row_count();
                Some((first_row, block, layout))
            })
    }
}

/// A place in the drawn document: a row, counted from 0 at the first block's header, and a column,
/// counted as the row is drawn (a tab runs to the next stop of 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub row: usize,
    pub column: usize,
}

/// The header text, where each line starts, and the colour of one block.
struct BlockLayout {
    header: String,
    line_starts: Vec<usize>,
    spans: Vec<Span>,
}

impl BlockLayout {
    fn of(block: &WireBlock, colours: &dyn Colours) -> BlockLayout {
        let shown = block.state == "shown";
        BlockLayout {
            header: header_text(block),
            line_starts: if shown {
                line_starts(&block.text)
            } else {
                vec![]
            },
            spans: if shown {
                colours.colour(&block.file, &block.text)
            } else {
                vec![]
            },
        }
    }

    fn row_count(&self) -> usize {
        1 + self.line_starts.len()
    }

    /// Row 0 is the header; row `n` is the block's line `n`, counted from 1.
    fn row(&self, block: &WireBlock, row: usize) -> Row {
        let Some(index) = row.checked_sub(1) else {
            return Row::Header {
                text: self.header.clone(),
            };
        };
        let range = self.line_range(&block.text, index);
        Row::Line {
            line: block.lines.0 + index,
            runs: runs_of(&block.text, range, &self.spans),
        }
    }

    /// The bytes of line `index` (from 0) without its line end, `\n` or `\r\n`.
    fn line_range(&self, text: &str, index: usize) -> Range<usize> {
        let start = self.line_starts[index];
        let end = self
            .line_starts
            .get(index + 1)
            .copied()
            .unwrap_or(text.len());
        let line = text[start..end].trim_end_matches('\n');
        let line = line.strip_suffix('\r').unwrap_or(line);
        start..start + line.len()
    }

    /// Where `byte` of the block's text is drawn, its row counted from the block's header. `None`
    /// when no line shows it, or it is inside a character.
    fn place_of(&self, block: &WireBlock, byte: usize) -> Option<Place> {
        let before = block.text.get(..byte)?;
        let lines_begun = self.line_starts.partition_point(|start| *start <= byte);
        let line_start = self.line_starts[lines_begun.checked_sub(1)?];
        Some(Place {
            row: lines_begun,
            column: before[line_start..].chars().fold(0, column_after),
        })
    }

    /// The byte of the character drawn at `place`, or of the line's end when the line is shorter.
    /// `None` on the header.
    fn byte_at(&self, block: &WireBlock, place: Place) -> Option<usize> {
        let index = place.row.checked_sub(1)?;
        let range = self.line_range(&block.text, index);
        let within_the_line = block.text[range.clone()]
            .char_indices()
            .scan(0, |column, (at, character)| {
                *column = column_after(*column, character);
                Some((at, *column))
            })
            .find(|(_, end)| *end > place.column)
            .map_or(range.len(), |(at, _)| at);
        Some(range.start + within_the_line)
    }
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

/// Where each line of `text` starts. A last line end has no empty line after it, and an empty
/// text has no line: `a\nb\n` gives 0 and 2.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .filter(|start| *start < text.len())
        .collect()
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

/// The column after `character` drawn at `column`: the next one, or for a tab the next stop of 4.
/// A tab at column 1 or at column 3 ends at column 4.
fn column_after(column: usize, character: char) -> usize {
    match character {
        '\t' => column + TAB_WIDTH - column % TAB_WIDTH,
        _ => column + 1,
    }
}
