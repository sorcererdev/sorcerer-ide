//! Following a place in the text through a change of which blocks there are: a block is divided, two are made
//! one, or a block goes or is found again.

use std::cell::OnceCell;
use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::out_of_date::{is_in_the_list, is_up_to_date};
use crate::selections::hidden_indent::FirstLine;
use crate::selections::position::Position;
use crate::selections::text::LineStarts;

/// Where a place in the blocks there were is in the blocks there are. A person's cursor stays on its line of
/// its file, whichever block shows that line now.
///
/// Block 1 has the lines 35 to 38 of a file, and is divided: it keeps 35 to 37, and line 38 is the new
/// block 2. A place 22 bytes into line 38 is then in block 2, at byte 22.
pub(crate) struct ThroughTheList<'a> {
    before: &'a [WireBlock],
    after: &'a [WireBlock],
    lines_before: LinesOfAList<'a>,
    lines_after: LinesOfAList<'a>,
}

/// Where the lines of each block of a list start, found once for a block, when it is first asked for. The rows of one
/// screen are often of one block, and to find them in 100,000 lines takes a millisecond.
struct LinesOfAList<'a> {
    blocks: &'a [WireBlock],
    /// One for each block, in the same order.
    found: Vec<OnceCell<LineStarts>>,
}

impl<'a> LinesOfAList<'a> {
    fn of(blocks: &'a [WireBlock]) -> LinesOfAList<'a> {
        LinesOfAList {
            blocks,
            found: blocks.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    /// Those of `block`, or `None` where the list does not have it.
    fn starts_of(&self, block: &WireBlock) -> Option<&LineStarts> {
        let is_it = |one: &WireBlock| one.number == block.number;
        let index = self.blocks.iter().position(is_it)?;
        Some(self.found[index].get_or_init(|| LineStarts::of(&block.text)))
    }
}

/// A line of a file, counted from 1, and how many bytes into it a place is.
struct PlaceInFile {
    line: usize,
    bytes_in: usize,
}

impl<'a> ThroughTheList<'a> {
    pub(crate) fn of(before: &'a [WireBlock], after: &'a [WireBlock]) -> ThroughTheList<'a> {
        ThroughTheList {
            before,
            after,
            lines_before: LinesOfAList::of(before),
            lines_after: LinesOfAList::of(after),
        }
    }

    /// Where `at` is now: on the same line of the same text, or else as near to where it was as there is a
    /// place. `None` only where no block of `after` shows a text.
    ///
    /// With its line in no block any more it is at the start of the nearest line of its file, the one above
    /// where two are as near. With no block left of its file it is at the start of the block that has the
    /// place of its block in the order, or of the last block.
    ///
    /// A place in a block that is not in `before` is of a text that is newer than these, and stays.
    pub(crate) fn place(&self, at: Position) -> Option<Position> {
        let Some(index) = self.before.iter().position(|one| one.number == at.block) else {
            return Some(at);
        };
        let was = &self.before[index];
        self.on_its_line(was, at)
            .or_else(|| self.in_its_block(at))
            .or_else(|| self.on_the_nearest_line(was, at))
            .or_else(|| self.where_its_block_was(index))
    }

    /// Whether the text around `at` is shown still: its line is, or its block. Otherwise [`Self::place`] gives
    /// a place in a text that `at` never was in.
    pub(crate) fn still_shows(&self, at: Position) -> bool {
        let was = self.block_before(at);
        was.is_none_or(|was| self.on_its_line(was, at).is_some() || self.in_its_block(at).is_some())
    }

    /// Whether `at` was in a block with no text, and [`Self::place`] has it in one of the same file.
    ///
    /// Such a block had no text to lose. A person who empties theirs with `d d` has the core take it out a moment
    /// later, and what they pressed meanwhile was for the next line, which is where the place goes.
    pub(crate) fn goes_on_from_an_empty_block(&self, at: Position) -> bool {
        let is_of_the_file_of = |was: &WireBlock| {
            let place = self.place(at);
            let is =
                place.and_then(|place| self.after.iter().find(|one| one.number == place.block));
            is.is_some_and(|is| is.file == was.file)
        };
        self.block_before(at)
            .is_some_and(|was| was.text.is_empty() && is_of_the_file_of(was))
    }

    fn block_before(&self, at: Position) -> Option<&'a WireBlock> {
        self.before.iter().find(|one| one.number == at.block)
    }

    /// Where the stretch from `start` to `end` is now, or `None` where it is no longer known to be the same
    /// text. It is for what is changed later and not looked at again before that.
    ///
    /// It is known where the version of the file is the same, and where all of the block up to the stretch is
    /// as it was.
    pub(crate) fn stretch(&self, start: Position, end: Position) -> Option<(Position, Position)> {
        let now = (self.known_place(start)?, self.known_place(end)?);
        let is_the_same =
            text_between(self.before, start, end)? == text_between(self.after, now.0, now.1)?;
        is_the_same.then_some(now)
    }

    /// Where `bytes` of the block with this `number` are now, with the number of the one block that has them all. `None`
    /// where they are not known to have the same text, or are in two blocks.
    ///
    /// Where a block ends the next one begins, and the bytes are in the one that has their text. A cursor has no bytes
    /// and goes with the character it is on.
    pub(crate) fn in_one_block(
        &self,
        number: u64,
        bytes: &Range<usize>,
    ) -> Option<(u64, Range<usize>)> {
        let was = self.before.iter().find(|one| one.number == number)?;
        let text = was.text.get(bytes.clone())?;
        let at_the_cursor = was.text[bytes.start..].chars().next();
        let with_the_cursor = bytes.start + at_the_cursor.map_or(0, char::len_utf8);
        let sought = was.text.get(bytes.start..bytes.end.max(with_the_cursor))?;
        let start = self
            .start_of_the_text(sought, was, bytes.start)
            .or_else(|| self.start_of_the_text(text, was, bytes.start))?;
        Some((start.block, start.byte..start.byte + bytes.len()))
    }

    /// Where `text` begins now, all of it in one block. It was at `byte` of `was`.
    fn start_of_the_text(&self, text: &str, was: &WireBlock, byte: usize) -> Option<Position> {
        let is_there = |at: &Position| {
            let mut blocks = self.after.iter();
            let block = blocks.find(|one| one.number == at.block);
            let from_there = block.and_then(|block| block.text.get(at.byte..));
            from_there.is_some_and(|from_there| from_there.starts_with(text))
        };
        let at = Position {
            block: was.number,
            byte,
        };
        let on_its_line = self.on_its_line_in_each(was, at).find(is_there);
        on_its_line.or_else(|| self.in_its_unchanged_block(was, at).filter(is_there))
    }

    fn known_place(&self, at: Position) -> Option<Position> {
        let was = self.block_before(at)?;
        self.on_its_line(was, at)
            .or_else(|| self.in_its_unchanged_block(was, at))
    }

    /// The same byte of its own block, where all of the block up to it is as it was.
    fn in_its_unchanged_block(&self, was: &WireBlock, at: Position) -> Option<Position> {
        let is = self.after.iter().find(|one| one.number == at.block)?;
        let is_as_it_was = is.text.get(..at.byte)? == was.text.get(..at.byte)?;
        is_as_it_was.then_some(at)
    }

    /// The same line in a block that shows it at the same version of the file: in its own block, where that
    /// still has it, and otherwise in the first that does.
    fn on_its_line(&self, was: &WireBlock, at: Position) -> Option<Position> {
        self.on_its_line_in_each(was, at).next()
    }

    /// The same in each block that has the line, in that order. The end of a block that is divided is on the first line
    /// of the next one too.
    fn on_its_line_in_each(&self, was: &WireBlock, at: Position) -> impl Iterator<Item = Position> {
        let place = PlaceInFile::of(was, at.byte, &self.lines_before);
        let its_own = || self.after.iter().filter(|one| one.number == was.number);
        // With its own block taken out, only one that shows the same code again has the place: not the next block, on the
        // first line of which that one ends.
        let its_own_is_taken_out = its_own().any(|one| !is_in_the_list(one));
        let listed = its_own()
            .chain(self.after)
            .filter(|one| is_in_the_list(one))
            .filter(move |one| !its_own_is_taken_out || shows_all_of(one, was));
        let taken_out = self.after.iter().filter(|one| !is_in_the_list(one));
        listed
            .chain(taken_out)
            .filter(|one| are_of_one_text(one, was))
            .filter_map(move |one| place.as_ref()?.in_block(one, &self.lines_after))
    }

    /// The same byte of the block with the same number, or the end of its text where that is nearer. A block
    /// that had a text here keeps one, though it may be empty and out of date.
    fn in_its_block(&self, at: Position) -> Option<Position> {
        let is = self.after.iter().find(|one| one.number == at.block)?;
        Some(Position {
            byte: is.text.floor_char_boundary(at.byte),
            ..at
        })
    }

    /// The start of the line nearest to its own among those of its file.
    fn on_the_nearest_line(&self, was: &WireBlock, at: Position) -> Option<Position> {
        let line = PlaceInFile::of(was, at.byte, &self.lines_before)?.line;
        let nearest_of = |one: &'a WireBlock| {
            let last = one.lines.0 + self.lines_after.starts_of(one)?.count() - 1;
            Some((one, line.clamp(one.lines.0, last)))
        };
        let of_its_file = self.shown().filter(|one| one.file == was.file);
        let (block, line) = of_its_file
            .filter_map(nearest_of)
            .min_by_key(|(_, nearest)| (nearest.abs_diff(line), *nearest))?;
        PlaceInFile { line, bytes_in: 0 }.in_block(block, &self.lines_after)
    }

    /// The first byte of the block that is number `index` in the order now, counted from 0, or of the next
    /// one that shows a text, or else of the last.
    fn where_its_block_was(&self, index: usize) -> Option<Position> {
        let from_there_on = self.after.iter().skip(index).find(|one| shows_a_text(one));
        let block = from_there_on.or_else(|| self.shown().last())?;
        Some(Position {
            block: block.number,
            byte: 0,
        })
    }

    fn shown(&self) -> impl Iterator<Item = &'a WireBlock> + use<'a> {
        self.after.iter().filter(|one| shows_a_text(one))
    }
}

impl PlaceInFile {
    /// Where byte `byte` of `block`, one of `blocks`, is in its file. The end of a text is on its last line,
    /// behind the line end.
    fn of(block: &WireBlock, byte: usize, list: &LinesOfAList) -> Option<PlaceInFile> {
        let starts = list.starts_of(block)?;
        let index = starts.index_of(byte)?;
        let start = starts.start_of(index)?;
        Some(PlaceInFile {
            line: block.lines.0 + index,
            bytes_in: byte - start + bytes_of_the_line_above(list.blocks, block, index),
        })
    }

    /// The same place in `block`, one of `blocks`, or `None` where that does not show the line. Bytes of the line
    /// that are in a block above are at its start.
    fn in_block(&self, block: &WireBlock, list: &LinesOfAList) -> Option<Position> {
        let index = self.line.checked_sub(block.lines.0)?;
        let start = list.starts_of(block)?.start_of(index)?;
        let above = bytes_of_the_line_above(list.blocks, block, index);
        shows_a_text(block).then(|| Position {
            block: block.number,
            byte: start + self.bytes_in.saturating_sub(above),
        })
    }
}

/// How many bytes of the line `index` of `block`, counted from 0, are in the blocks above it. It is 0 but for
/// the first line of a block that begins inside a line, and the core says of none that it does. An undo can
/// leave `    }` as the last of block 1 and its line end as all of block 2, until the two are made one: 5
/// bytes of the line of block 2 are then above it.
fn bytes_of_the_line_above(blocks: &[WireBlock], block: &WireBlock, index: usize) -> usize {
    if index > 0 {
        return 0;
    }
    let above = blocks.iter().take_while(|one| one.number != block.number);
    above
        .filter(|one| has_the_line_of(one, block))
        .filter_map(|one| one.text.rsplit('\n').next())
        .map(str::len)
        .sum()
}

/// `at`, but the start of a block that begins with the end of a line is the end of the block above, which has the line
/// up to there: the same place of the file. With `    }` as the last of block 1 and its line end as all of block 2,
/// byte 0 of block 2 is the byte behind the `}` in block 1. A block that has text of its own on that line keeps
/// the place: with `    fn later` there, an `x` at its front is for its own first blank.
///
/// The end of a block of which an undo has left nothing, or only blanks, is the start of the block below that has the
/// rest of the line, and it is so whether the blanks are hidden or not.
/// What is typed there, and what a line made beside it has as its indent, is then as it is once the core has told
/// that they are one block again.
pub(crate) fn on_the_line_it_is_in(at: Position, blocks: &[WireBlock]) -> Position {
    let Some(index) = blocks.iter().position(|one| one.number == at.block) else {
        return at;
    };
    let block = &blocks[index];
    if ends_in_blanks(block) {
        let on_the_text = at_the_start_of_the_next(at, blocks, goes_on_in);
        if on_the_text != at {
            return on_the_text;
        }
    }
    if at.byte > 0 || !has_nothing_on_its_first_line(block) {
        return at;
    }
    let mut above = blocks[..index].iter().rev();
    let begins = above.find(|one| has_the_start_of_the_line(one, block) && !ends_in_blanks(one));
    begins.map_or(at, |one| Position {
        block: one.number,
        byte: one.text.len(),
    })
}

/// Whether the line that `block` ends on has nothing but blanks up to there.
fn ends_in_blanks(block: &WireBlock) -> bool {
    let last_line = block.text.rsplit('\n').next().unwrap_or_default();
    last_line.trim_matches([' ', '\t']).is_empty()
}

/// Whether `block` is empty or begins with a line end.
fn has_nothing_on_its_first_line(block: &WireBlock) -> bool {
    block.text.is_empty() || block.text.starts_with(['\n', '\r'])
}

fn begin_on_one_line(one: &WireBlock, other: &WireBlock) -> bool {
    are_typed_in_as_one(one, other) && one.lines.0 == other.lines.0
}

/// The other way: `at`, but the end of a block that ends inside a line is the start of the block below it, which
/// goes on with that line. Behind the `}` of that example it is byte 0 of block 2.
///
/// A line made there has the line end of block 2 for its own, and needs no other.
pub(crate) fn where_its_line_goes_on(at: Position, blocks: &[WireBlock]) -> Position {
    at_the_start_of_the_next(at, blocks, has_the_start_of_the_line)
}

/// The same behind the last line end of a block too: behind that of block 1 begins the first line of block 2, where
/// the file goes on there. The two are one place of the file.
pub(crate) fn where_the_file_goes_on(at: Position, blocks: &[WireBlock]) -> Position {
    at_the_start_of_the_next(at, blocks, are_neighbors)
}

/// `at`, but the end of a block is the start of the first block below it with a text that `goes_on` from there.
fn at_the_start_of_the_next(
    at: Position,
    blocks: &[WireBlock],
    goes_on: fn(&WireBlock, &WireBlock) -> bool,
) -> Position {
    let Some(index) = blocks.iter().position(|one| one.number == at.block) else {
        return at;
    };
    let block = &blocks[index];
    let mut below = blocks[index + 1..].iter();
    let next = below.find(|one| !one.text.is_empty() && goes_on(block, one));
    next.filter(|_| at.byte == block.text.len())
        .map_or(at, start_of)
}

fn start_of(block: &WireBlock) -> Position {
    Position {
        block: block.number,
        byte: 0,
    }
}

/// Whether `block` begins inside a line, and `above` has what is before that.
fn has_the_start_of_the_line(above: &WireBlock, block: &WireBlock) -> bool {
    let ends_inside_a_line = !above.text.is_empty() && !above.text.ends_with('\n');
    ends_inside_a_line && has_the_line_of(above, block)
}

/// Whether the first line of `block`, one of `blocks`, is begun in a block above it.
pub(crate) fn first_line_of(block: &WireBlock, blocks: &[WireBlock]) -> FirstLine {
    let mut above = blocks.iter().take_while(|one| one.number != block.number);
    if above.any(|one| has_the_start_of_the_line(one, block)) {
        FirstLine::BegunAbove
    } else {
        FirstLine::Whole
    }
}

/// Whether `above` ends on the line that `block` begins on.
fn has_the_line_of(above: &WireBlock, block: &WireBlock) -> bool {
    are_typed_in_as_one(above, block) && above.lines.1 == block.lines.0
}

/// Whether `below` goes on in the file where `above` ends, so that the two are one text.
pub(crate) fn are_neighbors(above: &WireBlock, below: &WireBlock) -> bool {
    let begins_right_below =
        are_typed_in_as_one(above, below) && above.lines.1 + 1 == below.lines.0;
    goes_on_in(above, below) || (above.text.ends_with('\n') && begins_right_below)
}

/// Whether the line that `above` ends on goes on in `below`. That of an empty block is the first line of the block
/// below it.
pub(crate) fn goes_on_in(above: &WireBlock, below: &WireBlock) -> bool {
    has_the_start_of_the_line(above, below)
        || (above.text.is_empty() && begin_on_one_line(above, below))
}

/// Whether both are parts of the same file at the same version.
fn are_of_one_text(one: &WireBlock, other: &WireBlock) -> bool {
    one.file == other.file && one.version == other.version
}

/// Whether `one` shows all of `other`, a block of the same file at the same version.
fn shows_all_of(one: &WireBlock, other: &WireBlock) -> bool {
    one.lines.0 <= other.lines.0 && other.lines.1 <= one.lines.1 && one.text.contains(&other.text)
}

/// Whether both are parts of the same file at the same version, and a text typed in one may belong in the other: nothing
/// goes on in a block that an agent took out, nor from there into another, as nothing is typed in it.
fn are_typed_in_as_one(one: &WireBlock, other: &WireBlock) -> bool {
    are_of_one_text(one, other) && is_in_the_list(one) && is_in_the_list(other)
}

/// Whether the window has a text of `block`: one that is out of date keeps the last, if there was one.
fn shows_a_text(block: &WireBlock) -> bool {
    is_up_to_date(block) || !block.text.is_empty()
}

/// The text of `blocks` from `start` to `end`, which is not before it. `None` where one of them is no place.
fn text_between(blocks: &[WireBlock], start: Position, end: Position) -> Option<String> {
    let index_of = |at: Position| blocks.iter().position(|one| one.number == at.block);
    let (first, last) = (index_of(start)?, index_of(end)?);
    if first == last {
        return blocks[first]
            .text
            .get(start.byte..end.byte)
            .map(str::to_string);
    }
    let between = blocks.get(first + 1..last)?;
    let mut text = blocks[first].text.get(start.byte..)?.to_string();
    text.extend(between.iter().map(|one| one.text.as_str()));
    text.push_str(blocks[last].text.get(..end.byte)?);
    Some(text)
}
