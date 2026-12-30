//! The text a motion moves in: the lines of every block that shows its text, and the columns their
//! characters are drawn at. This is the one place that knows where a line starts and ends, how
//! wide a character is drawn, and which row a line is on.

use std::ops::{Range, RangeInclusive};

use crate::selections::hidden_indent::{FirstLine, HiddenIndent};
use crate::selections::indentation::Level;
use crate::selections::matches::{Matches, MatchesOfABlock};
use crate::selections::position::Position;
use crate::to_review::MarksOfABlock;

/// How many columns a tab stop is apart.
pub(crate) const TAB_WIDTH: usize = 4;

/// A place in the drawn document: a row, counted from 0 at the first block's header, and a column,
/// counted from the left edge as the row is drawn (a tab runs to the next stop of 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub row: usize,
    pub column: usize,
}

/// Where each line of a block's text starts. A last line end has no empty line after it, and an
/// empty text has one empty line, to type in: `a\nb\n` gives 0 and 2, and no text at all gives 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineStarts(Vec<usize>);

impl LineStarts {
    pub fn of(text: &str) -> LineStarts {
        let after_a_line_end = text.match_indices('\n').map(|(at, _)| at + 1);
        LineStarts(
            std::iter::once(0)
                .chain(after_a_line_end.filter(|start| *start < text.len()))
                .collect(),
        )
    }

    /// How many lines there are.
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Which line `byte` is on, from 0. The end of the text is on the last line.
    pub(crate) fn index_of(&self, byte: usize) -> Option<usize> {
        self.0
            .partition_point(|start| *start <= byte)
            .checked_sub(1)
    }

    /// Line `index`, from 0, of `text`, which these starts were found in and which is the text of
    /// the block numbered `block`, that hides `hidden`.
    pub(crate) fn line<'a>(
        &self,
        block: u64,
        text: &'a str,
        index: usize,
        hidden: &HiddenIndent,
    ) -> Option<Line<'a>> {
        let start = self.start_of(index)?;
        let past_the_line_end = self.start_of(index + 1).unwrap_or(text.len());
        let line = text[start..past_the_line_end].trim_end_matches('\n');
        let line = line.strip_suffix('\r').unwrap_or(line);
        Some(Line {
            block,
            start,
            hidden: hidden.length_in(line, start),
            text: line,
            past_the_line_end,
        })
    }

    /// The byte that line `index`, from 0, starts at.
    pub(crate) fn start_of(&self, index: usize) -> Option<usize> {
        self.0.get(index).copied()
    }
}

/// One line of a block. Line 36 of version A of `fixed_clock.rs` starts at byte 1020, ends at 1037,
/// where its line end is, and byte 1038 is past its line end. Its bytes are those of the block's
/// text.
///
/// It begins at two places. Its start is where it begins in the file, and its edge where it is drawn from, behind
/// what its block hides. What a person sees or moves on goes by the edge, and what is taken or put in as whole
/// lines by the start.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    block: u64,
    start: usize,
    /// How many of its first bytes are hidden.
    hidden: usize,
    /// Without its line end, `\n` or `\r\n`.
    text: &'a str,
    past_the_line_end: usize,
}

impl Line<'_> {
    /// The position at `byte` of this line's block.
    pub fn at(&self, byte: usize) -> Position {
        Position {
            block: self.block,
            byte,
        }
    }

    /// The bytes of the line in the file, without its line end.
    pub fn bytes(&self) -> Range<usize> {
        self.start..self.end()
    }

    /// The bytes of the line that are drawn: from its left edge up to its line end.
    pub fn drawn_bytes(&self) -> Range<usize> {
        self.edge()..self.end()
    }

    /// Where the line starts in the file. It is for what takes or puts in whole lines.
    pub fn start(&self) -> usize {
        self.start
    }

    /// Where the line is drawn from: its start, and the hidden blanks it has. For a person the line begins
    /// here, and no cursor is before it.
    pub fn edge(&self) -> usize {
        self.start + self.hidden
    }

    /// Where the line's characters end, which is where its line end is, if it has one.
    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// The line's characters as they are drawn, without its line end and without what is hidden.
    pub fn drawn_text(&self) -> &str {
        &self.text[self.hidden..]
    }

    /// Whether nothing of the line is drawn: it is empty, or has no more than hidden blanks.
    pub fn is_drawn_empty(&self) -> bool {
        self.drawn_text().is_empty()
    }

    /// Where the next line starts, or where the text ends.
    pub fn past_the_line_end(&self) -> usize {
        self.past_the_line_end
    }

    /// The first character that is no space and no tab, or the end of a line with none.
    pub fn first_non_blank(&self) -> usize {
        self.text
            .find(|character| !matches!(character, ' ' | '\t'))
            .map_or(self.end(), |at| self.start + at)
    }

    /// Whether something else than blanks is on the line.
    pub(crate) fn has_text(&self) -> bool {
        self.first_non_blank() < self.end()
    }

    /// The blanks that the line is drawn with at its start, but no more than those before `byte`. Where four are
    /// hidden, `        1` has none for byte 4 of it, and four for any byte from 8 on.
    pub(crate) fn drawn_blanks_before(&self, byte: usize) -> &str {
        let up_to = byte.min(self.first_non_blank()).max(self.edge());
        &self.text[self.hidden..up_to - self.start]
    }

    /// `byte`, or the first character after it that is no blank, or the line's end.
    pub(crate) fn past_the_blanks_at(&self, byte: usize) -> usize {
        self.characters()
            .find(|(at, character)| *at >= byte && !matches!(character, ' ' | '\t'))
            .map_or(self.end(), |(at, _)| at)
    }

    /// `count` characters before `byte`, or the line's left edge when it is nearer. `None` at the
    /// left edge. `byte` must be at a character boundary of the block's text: inside a
    /// character, this panics.
    pub fn back(&self, byte: usize, count: usize) -> Option<usize> {
        self.drawn_text()[..self.within(byte)]
            .char_indices()
            .rev()
            .take(count)
            .last()
            .map(|(at, _)| self.edge() + at)
    }

    /// `count` characters after `byte`, or the line's end when it is nearer. `None` at the line's
    /// end. `byte` must be at a character boundary of the block's text: inside a character, this
    /// panics.
    pub fn forward(&self, byte: usize, count: usize) -> Option<usize> {
        let within = self.within(byte);
        self.drawn_text()[within..]
            .char_indices()
            .take(count)
            .last()
            .map(|(at, character)| self.edge() + within + at + character.len_utf8())
    }

    /// `byte`, pulled back from the line's end onto its last character. A line with no characters
    /// has only its left edge to rest on.
    pub fn on_a_character(&self, byte: usize) -> usize {
        if byte < self.end() {
            byte
        } else {
            self.back(self.end(), 1).unwrap_or(self.edge())
        }
    }

    /// The character that starts at `byte`, or `None` at the line's end. `byte` must be at a
    /// character boundary of the block's text. On line 36 of version A, byte 1033 is `t`.
    pub fn character_at(&self, byte: usize) -> Option<char> {
        self.drawn_text()[self.within(byte)..].chars().next()
    }

    /// The characters of the line that are drawn, each with the byte it starts at, but not its line end. Line
    /// 36 of version A, where nothing is hidden, gives 1020 for the first of its blanks and 1036 for its last
    /// character, `e`.
    pub fn characters(&self) -> impl Iterator<Item = (usize, char)> + '_ {
        self.drawn_text()
            .char_indices()
            .map(|(at, character)| (self.edge() + at, character))
    }

    /// The column `byte` is drawn at, counted from the left edge. The line end has one column and all of it is
    /// there: in `a\r\n` bytes 1, 2 and 3 are all at column 1. `byte` must be at a character boundary of the
    /// block's text: inside a character, this panics.
    pub fn column_of(&self, byte: usize) -> usize {
        self.column_from((self.edge(), 0), byte)
    }

    /// The byte of the character drawn at `column`, or the line's end when the line is shorter.
    pub fn byte_at(&self, column: usize) -> usize {
        self.characters()
            .scan(0, |end, (at, character)| {
                *end = column_after(*end, character);
                Some((at, *end))
            })
            .find(|(_, end)| *end > column)
            .map_or(self.end(), |(at, _)| at)
    }

    /// The columns of this line that `bytes` of its block take, or `None` when they take none of what is
    /// drawn. A line end is one column past the last character: the whole of line 36 of version A, which
    /// has 17 characters, is `0..18`.
    pub fn columns_in(&self, bytes: &Range<usize>) -> Option<Range<usize>> {
        self.columns_of(std::slice::from_ref(bytes)).pop()
    }

    /// The columns that each of `stretches` takes, as [`Line::columns_in`] has them, without those that take none.
    /// Where they are in the order of the line it is gone over once, however many there are.
    pub(crate) fn columns_of(&self, stretches: &[Range<usize>]) -> Vec<Range<usize>> {
        let at_the_edge = (self.edge(), 0);
        let columns = stretches.iter().scan(at_the_edge, |reached, bytes| {
            let from = bytes.start.max(self.edge());
            let to = bytes.end.min(self.past_the_line_end);
            if from >= to {
                return Some(None);
            }
            let start = self.column_from(*reached, from);
            let end = self.column_from((from, start), to);
            *reached = (to, end);
            let line_end = usize::from(to > self.end());
            Some(Some(start..end + line_end))
        });
        columns.flatten().collect()
    }

    /// The column `byte` is drawn at, where the byte and the column of `known` are those of a place on the line. Only
    /// what is between the two is gone over, unless `byte` is before that place.
    fn column_from(&self, known: (usize, usize), byte: usize) -> usize {
        let (known, column) = if known.0 <= byte {
            known
        } else {
            (self.edge(), 0)
        };
        self.drawn_text()[self.within(known)..self.within(byte)]
            .chars()
            .fold(column, column_after)
    }

    /// How far into the characters that are drawn `byte` is.
    fn within(&self, byte: usize) -> usize {
        let drawn = self.drawn_bytes();
        byte.clamp(drawn.start, drawn.end) - drawn.start
    }
}

impl<'a> Line<'a> {
    /// As [`Line::drawn_text`], for as long as the text of the block is there.
    pub(crate) fn into_drawn_text(self) -> &'a str {
        &self.text[self.hidden..]
    }

    /// The same from `byte` on, which is on it.
    pub(crate) fn into_drawn_text_from(self, byte: usize) -> &'a str {
        &self.into_drawn_text()[self.within(byte)..]
    }

    /// All the blanks that the line is drawn with at its start.
    pub(crate) fn into_drawn_indent(self) -> &'a str {
        &self.text[self.hidden..self.first_non_blank() - self.start]
    }
}

/// The column after `character` drawn at `column`: the next one, or for a tab the next stop of 4.
/// A tab at column 1 or at column 3 ends at column 4.
pub(crate) fn column_after(column: usize, character: char) -> usize {
    match character {
        '\t' => column + TAB_WIDTH - column % TAB_WIDTH,
        _ => column + 1,
    }
}

/// The text of a document, as lines counted from 0 at its first block that shows its text. A block
/// that shows none has no line, so a motion counted in lines never stops at one. One that is shown
/// and empty has one empty line.
///
/// With version A of `fixed_clock.rs` alone in the document, line 0 is on row 1, below the header,
/// and `line_count()` is 38.
pub struct DocumentText<'a> {
    blocks: Vec<BlockInDocument<'a>>,
}

/// One block to make the text of. Lines 10 to 12 of a file, as block 2, have `number` 2 and
/// `first_line_in_file` 10.
#[derive(Clone, Copy, Debug)]
pub struct BlockText<'a> {
    pub number: u64,
    pub text: &'a str,
    /// Those of `text`, or none for a block that shows no text.
    pub line_starts: &'a LineStarts,
    /// The indentation of `text` that is not drawn.
    pub hidden: &'a HiddenIndent,
    /// How far apart its indentations are.
    pub level: Level,
    pub first_line_in_file: usize,
    /// The bytes that match what is looked for, in order and apart. None where nothing is.
    pub matches: &'a [Range<usize>],
    /// What of the block's file is to review.
    pub marks: MarksOfABlock<'a>,
}

/// A stretch of the text of one block, and where it starts.
pub(crate) struct Piece<'a> {
    pub(crate) at: Position,
    pub(crate) text: &'a str,
}

/// One block, and what stands above it in the document.
struct BlockInDocument<'a> {
    number: u64,
    text: &'a str,
    line_starts: &'a LineStarts,
    hidden: &'a HiddenIndent,
    level: Level,
    first_line_in_file: usize,
    matches: &'a [Range<usize>],
    marks: MarksOfABlock<'a>,
    /// The row of its header.
    first_row: usize,
    /// How many lines the blocks above it have.
    first_line: usize,
}

impl<'a> DocumentText<'a> {
    /// The text of `blocks`, top first. A block that shows no text is given with no line starts.
    pub fn of(blocks: impl Iterator<Item = BlockText<'a>>) -> DocumentText<'a> {
        let blocks = blocks
            .scan((0, 0), |above, block| {
                let (first_row, first_line) = *above;
                *above = (
                    first_row + rows_of_a_block(block.line_starts.count()),
                    first_line + block.line_starts.count(),
                );
                Some(BlockInDocument {
                    number: block.number,
                    text: block.text,
                    line_starts: block.line_starts,
                    hidden: block.hidden,
                    level: block.level,
                    first_line_in_file: block.first_line_in_file,
                    matches: block.matches,
                    marks: block.marks,
                    first_row,
                    first_line,
                })
            })
            .collect();
        DocumentText { blocks }
    }

    /// How many lines the blocks have together.
    pub fn line_count(&self) -> usize {
        self.blocks
            .last()
            .map_or(0, |last| last.first_line + last.line_starts.count())
    }

    /// Line `number` of the document, from 0.
    pub fn line(&self, number: usize) -> Option<Line<'a>> {
        let block = self.block_of_line(number)?;
        let index = number - block.first_line;
        block
            .line_starts
            .line(block.number, block.text, index, block.hidden)
    }

    /// The number of the line `position` is on. `None` when there is no such position: its block is
    /// gone or shows no text, or its byte is past the text or inside a character.
    pub fn number_of_line_at(&self, position: Position) -> Option<usize> {
        let block = self.block_of(position)?;
        if !block.text.is_char_boundary(position.byte) {
            return None;
        }
        let index = block.line_starts.index_of(position.byte)?;
        Some(block.first_line + index)
    }

    /// The line `position` is on.
    pub fn line_at(&self, position: Position) -> Option<Line<'a>> {
        self.line(self.number_of_line_at(position)?)
    }

    /// The numbers of the lines of the block numbered `block`.
    pub(crate) fn lines_of_the_block(&self, block: u64) -> Option<Range<usize>> {
        let block = self.blocks.iter().find(|one| one.number == block)?;
        Some(block.first_line..block.first_line + block.line_starts.count())
    }

    /// Whether the line `number` is the first of its block and goes on with the last one of the block above.
    pub(crate) fn is_begun_above(&self, number: usize) -> bool {
        self.block_of_line(number).is_some_and(|block| {
            block.first_line == number && block.hidden.first_line() == FirstLine::BegunAbove
        })
    }

    /// The left edge of the first line; `None` when no block shows its text.
    pub fn first_position(&self) -> Option<Position> {
        self.line(0).map(|line| line.at(line.edge()))
    }

    /// The place of the character just before `position`: the line end counts as one, so before
    /// byte 1038 of version A, the start of line 37, it is byte 1037, and before byte 1037 it is
    /// 1036. Before a line's left edge it is the end of the line above. `None` at the left edge of the document's
    /// first line, and where `position` is no place.
    pub fn character_before(&self, position: Position) -> Option<Position> {
        let line = self.line_at(position)?;
        if position.byte > line.end() {
            Some(line.at(line.end()))
        } else if position.byte > line.edge() {
            line.back(position.byte, 1).map(|byte| line.at(byte))
        } else {
            let above = self.line(self.number_of_line_at(position)?.checked_sub(1)?)?;
            Some(above.at(above.end()))
        }
    }

    /// The line end that a line made from the one `position` is on gets: that line's own, or where it has
    /// none that of the line above it in its block. It is `\n` in a block of one line with none.
    pub(crate) fn line_end_like_that_at(&self, position: Position) -> &'static str {
        self.line_end_known_at(position).unwrap_or("\n")
    }

    /// The same, or `None` where neither that line nor one above it in its block has a line end.
    pub(crate) fn line_end_known_at(&self, position: Position) -> Option<&'static str> {
        let (block, line) = self.block_of(position).zip(self.line_at(position))?;
        let (above, _) = block.text[..line.past_the_line_end()].rsplit_once('\n')?;
        Some(if above.ends_with('\r') { "\r\n" } else { "\n" })
    }

    /// The place of the character before `position`, or `position` itself at its block's start: an edit
    /// changes the text of one block.
    pub(crate) fn one_back_in_its_block(&self, position: Position) -> Position {
        self.character_before(position)
            .filter(|before| before.block == position.block)
            .unwrap_or(position)
    }

    /// The place past the character at `position`. A line end counts as one, but not that of the
    /// document's last line, which has no line below it: from byte 1037 of version A it is 1038,
    /// and from byte 1045, the end of line 38, it is 1045. What a line below hides is passed over. `None` where
    /// `position` is no place.
    pub(crate) fn past_the_character_at(&self, position: Position) -> Option<Position> {
        let number = self.number_of_line_at(position)?;
        let line = self.line(number)?;
        let past_the_line = || {
            if number + 1 == self.line_count() {
                line.at(position.byte.max(line.end()))
            } else {
                self.past_the_line(number, &line)
            }
        };
        let next_on_the_line = line.forward(position.byte, 1).map(|byte| line.at(byte));
        Some(next_on_the_line.unwrap_or_else(past_the_line))
    }

    /// Where the drawn text goes on behind the line end of `line`, which has the number `number`: the left edge
    /// of the line below it in its block, or the end of its block's text.
    pub(crate) fn past_the_line(&self, number: usize, line: &Line) -> Position {
        let end = line.at(line.past_the_line_end());
        let below = self.line(number + 1);
        below
            .map(|below| below.at(below.edge()))
            .filter(|edge| edge.block == end.block)
            .unwrap_or(end)
    }

    /// `position` while there is such a place, and otherwise the nearest one before it in its
    /// block: with the block cut to its first two lines, byte 1044 of version A becomes 56, the end
    /// of line 2. No place lies inside a character or a line end, or behind that of the last line: in
    /// `ab\r\nx` byte 3 becomes 2. One in what a line hides goes on to the line's left edge. `None` when the
    /// block is gone or shows no text.
    pub fn nearest(&self, position: Position) -> Option<Position> {
        let block = self.block_of(position)?;
        let byte = block.text.floor_char_boundary(position.byte);
        let line = self.line_at(Position { byte, ..position })?;
        let drawn = line.drawn_bytes();
        Some(line.at(byte.clamp(drawn.start, drawn.end)))
    }

    /// `position`, or the left edge of its line where it is in what that hides. So the start of a whole line is
    /// where a cursor can be.
    pub(crate) fn not_before_the_edge(&self, position: Position) -> Position {
        self.line_at(position)
            .map_or(position, |line| line.at(position.byte.max(line.edge())))
    }

    /// The two positions, the one nearer the document's top first.
    pub fn in_order(&self, one: Position, other: Position) -> (Position, Position) {
        if self.order_of(one) <= self.order_of(other) {
            (one, other)
        } else {
            (other, one)
        }
    }

    /// The bytes of block `index`, counted from 0 at the top, that lie from `start` to `end`. A
    /// block between the two has all its bytes there, and one outside them has none.
    pub(crate) fn bytes_between(
        &self,
        start: Position,
        end: Position,
        index: usize,
    ) -> Range<usize> {
        let in_the_block = |position| match self.order_of(position) {
            (Some(block), byte) if block == index => byte,
            (Some(block), _) if block > index => usize::MAX,
            _ => 0,
        };
        in_the_block(start)..in_the_block(end)
    }

    /// The text from `start` to `end`: a piece for each block that has some of it, top first, and
    /// none that is empty. From byte 1033 to byte 1037 of version A it is `time`, at byte 1033.
    pub(crate) fn pieces_between(&self, start: Position, end: Position) -> Vec<Piece<'a>> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.line_starts.count() > 0)
            .map(|(index, block)| {
                let bytes = self.bytes_between(start, end, index);
                let from = bytes.start.min(block.text.len());
                Piece {
                    at: Position {
                        block: block.number,
                        byte: from,
                    },
                    text: &block.text[from..bytes.end.min(block.text.len())],
                }
            })
            .filter(|piece| !piece.text.is_empty())
            .collect()
    }

    /// The text of `piece` as it is drawn. Characters begin at a left edge or behind it, so the first line has
    /// something hidden only where the piece has it from its start in the file.
    pub(crate) fn drawn_text_of(&self, piece: &Piece) -> String {
        let hidden = self.hidden_in(piece.at.block).cloned().unwrap_or_default();
        let line = self.line_at(piece.at);
        if line.is_some_and(|line| line.start() == piece.at.byte) {
            return hidden.taken_from(piece.text, piece.at.byte);
        }
        let line_end = piece.text.find('\n').map_or(piece.text.len(), |at| at + 1);
        let (first, from_a_start) = piece.text.split_at(line_end);
        first.to_string() + &hidden.taken_from(from_a_start, piece.at.byte + line_end)
    }

    /// The indentation that the block numbered `number` hides, or `None` where it is not in the document.
    pub(crate) fn hidden_in(&self, number: u64) -> Option<&'a HiddenIndent> {
        let block = self.blocks.iter().find(|block| block.number == number)?;
        Some(block.hidden)
    }

    /// One level of indentation in the block numbered `number`, or `None` where it is not in the document.
    pub(crate) fn level_in(&self, number: u64) -> Option<Level> {
        let block = self.blocks.iter().find(|block| block.number == number)?;
        Some(block.level)
    }

    /// The matches of what is looked for, in every block.
    pub(crate) fn matches(&self) -> Matches<'a> {
        let blocks = self.blocks.iter();
        Matches::of(blocks.map(|block| MatchesOfABlock {
            block: block.number,
            stretches: block.matches,
        }))
    }

    /// The number in the document of line `wanted`, from 1, of the file that the block of `at`
    /// shows, or of the nearest line the block has. In a block of lines 10 to 12 with two lines
    /// above it in the document, line 11 is 3, and line 40 is 4. `None` when the block has no line.
    pub(crate) fn line_of_the_file(&self, at: Position, wanted: usize) -> Option<usize> {
        let block = self.block_of(at)?;
        let last = block.line_starts.count().checked_sub(1)?;
        let index = wanted.saturating_sub(block.first_line_in_file).min(last);
        Some(block.first_line + index)
    }

    /// The first line of each place that is to review, by its number in the document, the topmost first. Lines that
    /// agents took out are at the line below them. With line 36 of version A changed alone it is 35.
    pub(crate) fn places_to_review(&self) -> Vec<usize> {
        let of_a_block = |block: &BlockInDocument| {
            let begins = block.first_line_in_file;
            let shown = begins..begins + block.line_starts.count();
            let places = block.marks.places_in(shown).into_iter();
            let in_the_document = places.map(|line| block.first_line + line - begins);
            in_the_document.collect::<Vec<_>>()
        };
        self.blocks.iter().flat_map(of_a_block).collect()
    }

    /// The first character of line `number` that is not blank, or the last of a line of blanks.
    pub(crate) fn first_text_of(&self, number: usize) -> Option<Position> {
        let line = self.line(number)?;
        Some(line.at(line.on_a_character(line.first_non_blank())))
    }

    /// Where `position` is drawn. In version A of `fixed_clock.rs`, alone in the document, byte
    /// 1033 is at row 36, column 13. `None` when no row shows it.
    pub fn place_of(&self, position: Position) -> Option<Place> {
        let number = self.number_of_line_at(position)?;
        Some(Place {
            row: self.row_of(number)?,
            column: self.line(number)?.column_of(position.byte),
        })
    }

    /// The position drawn at `place`, or the nearest to it: on a header row or a gap that of the first line
    /// below, past the last row that of the last line, and past a line's end that end. In version A
    /// row 0, column 3 is byte 3. `None` when there is no line at all.
    pub fn nearest_to_place(&self, place: Place) -> Option<Position> {
        let line = self.line(self.line_on_or_below(place.row)?)?;
        Some(line.at(line.byte_at(place.column)))
    }

    /// The row that line `number` is drawn on: line 0 is on row 1, below its block's header.
    pub fn row_of(&self, number: usize) -> Option<usize> {
        let block = self.block_of_line(number)?;
        let index = number - block.first_line;
        (index < block.line_starts.count()).then(|| block.first_row + 1 + index)
    }

    /// The line on `row`; for a header row or a gap the first line below it, and past the last line, the
    /// last line. `None` when there is no line at all.
    pub fn line_on_or_below(&self, row: usize) -> Option<usize> {
        let last = self.line_count().checked_sub(1)?;
        let block = self.block_on_or_above_row(row)?;
        let lines_above = (row - block.first_row).saturating_sub(1);
        Some((block.first_line + lines_above).min(last))
    }

    /// The line on `row`; for a header row or a gap the last line above it, and above the first line, the
    /// first line. `None` when there is no line at all.
    pub fn line_on_or_above(&self, row: usize) -> Option<usize> {
        let last = self.line_count().checked_sub(1)?;
        let block = self.block_on_or_above_row(row)?;
        // The gap below a block has no line of its own, so no more than its lines have begun.
        let lines_begun = block.first_line + (row - block.first_row).min(block.line_starts.count());
        Some(lines_begun.saturating_sub(1).min(last))
    }

    /// The rows that show `position`: its own, and the one above it. The first row of a window is always a
    /// header, so a line is seen only below it. In version A, byte 0 is on row 1 and gives `0..=1`.
    pub fn rows_showing(&self, position: Position) -> Option<RangeInclusive<usize>> {
        let row = self.place_of(position)?.row;
        // A header is above every line, so no line is on row 0.
        Some(row - 1..=row)
    }

    fn block_of(&self, position: Position) -> Option<&BlockInDocument<'a>> {
        self.blocks
            .iter()
            .find(|block| block.number == position.block)
    }

    /// The block that line `number` is in, or the last one when there are not so many lines.
    fn block_of_line(&self, number: usize) -> Option<&BlockInDocument<'a>> {
        let begun = self
            .blocks
            .partition_point(|block| block.first_line <= number);
        self.blocks.get(begun.checked_sub(1)?)
    }

    /// The block whose header is on `row` or the nearest above it.
    fn block_on_or_above_row(&self, row: usize) -> Option<&BlockInDocument<'a>> {
        let begun = self.blocks.partition_point(|block| block.first_row <= row);
        self.blocks.get(begun.checked_sub(1)?)
    }

    /// What positions are ordered by: the place of the block from the top, then the byte.
    fn order_of(&self, position: Position) -> (Option<usize>, usize) {
        let block = self
            .blocks
            .iter()
            .position(|block| block.number == position.block);
        (block, position.byte)
    }
}

/// The rows that a block of `lines` lines takes: its header, its lines, and the gap before the block below.
/// The last block of a document has none below it, and so no gap. A block of 3 lines takes 5 rows.
pub(crate) fn rows_of_a_block(lines: usize) -> usize {
    1 + lines + 1
}
