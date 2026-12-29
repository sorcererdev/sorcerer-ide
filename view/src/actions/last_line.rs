//! The last line of a block once the view's edits are made. A last line end has no line after it, so a
//! last line that is left with no text must have a line end of its own, or there is no line to type on.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::edits::{Landing, MadeOf, Replaced};
use crate::selections::position::Position;

/// What the edits that reach the end of a block's text still need there.
///
/// Where characters go and leave the last line empty, below another line, it gets the line end that the
/// line above has: `b` taken out of `a\nb` leaves `a\n\n`. The same holds for a new line begun at the
/// end of the text. Where whole lines go that end the text with no line end, the line end before them
/// goes too: the line `b` taken out of `a\nb` leaves `a`. That of an empty line stays, as it is all
/// there is of that line: the line `b` taken out of `a\n\nb` leaves `a\n\n`.
///
/// A new line has its line end from the start, also where it begins with an indent: `enter` at the end of
/// `  a` leaves `  a\n  \n`.
///
/// Where `delete` takes a last line end out, none is put in its place, as more of the file may follow
/// the block: `b\n` deleted from `a\nb\n` leaves `a\n`. After `change` it is `a\n\n`, to type on.
///
/// Text that is put in, typed or pasted, needs nothing here. One that ends in a line end puts just that there, and no
/// empty line after it: `x\n` as characters, pasted after the `b` of `a\nb`, leaves `a\nbx\n`. Nor does a line
/// that goes on in the block below.
pub(crate) struct LastLine {
    /// The start of the last edit in the block.
    start: Position,
    /// The line end that is put in after that edit, or taken out before it.
    pub(crate) replaced: Replaced,
}

impl LastLine {
    /// Those of `blocks` where one is needed. `apart` are all the edits, in the order of their places,
    /// none of which overlaps or touches another.
    pub(crate) fn of_each(blocks: &[WireBlock], apart: &[Replaced]) -> Vec<LastLine> {
        blocks
            .iter()
            .filter_map(|block| LastLine::of(block, apart))
            .collect()
    }

    fn of(block: &WireBlock, apart: &[Replaced]) -> Option<LastLine> {
        let in_the_block: Vec<&Replaced> = apart
            .iter()
            .filter(|replaced| replaced.block == block.number)
            .collect();
        let (last, earlier) = in_the_block.split_last()?;
        if last.bytes.end != block.text.len() {
            return None;
        }
        let start = Position {
            block: block.number,
            byte: last.bytes.start,
        };
        let above = text_after(earlier, &block.text[..start.byte]);
        let has_a_last_line_end = block.text.ends_with('\n');
        let replaced = match last.made_of {
            MadeOf::DeletedCharacters | MadeOf::WholeLines if has_a_last_line_end => return None,
            MadeOf::TextPutIn | MadeOf::GoesOnBelow => return None,
            MadeOf::Characters | MadeOf::ANewLine | MadeOf::DeletedCharacters => {
                a_line_end_after(last, &above)?
            }
            MadeOf::WholeLines => the_line_end_before(start, &above)?,
        };
        Some(LastLine { start, replaced })
    }
}

/// `landing`, or where it is on one of `last_lines`, the same before the line end put in there.
pub(crate) fn landing_on(last_lines: &[LastLine], landing: Landing) -> Landing {
    let put_in_before_it = last_lines
        .iter()
        .filter(|last_line| last_line.start.block == landing.at.block)
        .filter(|last_line| last_line.start.byte <= landing.at.byte)
        .map(|last_line| last_line.replaced.text.len());
    Landing {
        back: landing.back + put_in_before_it.sum::<usize>(),
        ..landing
    }
}

/// The line end for the last line, after the edit `last`, or `None` where that line has text or is the
/// only one. `above` is what the text then has before the edit.
fn a_line_end_after(last: &Replaced, above: &str) -> Option<Replaced> {
    let up_to_an_indent = match last.made_of {
        MadeOf::ANewLine => last.text.trim_end_matches([' ', '\t']),
        _ => &last.text,
    };
    let line_end = line_end_of(up_to_an_indent).or_else(|| {
        let is_empty = last.text.is_empty();
        line_end_of(above).filter(|_| is_empty)
    })?;
    Some(Replaced {
        block: last.block,
        bytes: last.bytes.end..last.bytes.end,
        text: line_end.to_string(),
        made_of: MadeOf::Characters,
    })
}

/// The line end before `start`, taken out, or `None` where the line above has no text. `above` is what
/// the text then has before `start`.
fn the_line_end_before(start: Position, above: &str) -> Option<Replaced> {
    let line_end = line_end_of(above)?;
    let line_above = above.strip_suffix(line_end)?;
    let has_text = !line_above.is_empty() && !line_above.ends_with('\n');
    has_text.then(|| {
        let before = Position {
            byte: start.byte - line_end.len(),
            ..start
        };
        Replaced::lines_by_nothing(before, line_end.len())
    })
}

/// `text` once `edits`, all of which are in it, are made.
fn text_after(edits: &[&Replaced], text: &str) -> String {
    let (made, done) = edits
        .iter()
        .fold((String::new(), 0), |(made, done), replaced| {
            let up_to_it = &text[done..replaced.bytes.start];
            (made + up_to_it + &replaced.text, replaced.bytes.end)
        });
    made + &text[done..]
}

/// The line end that `text` ends with, one byte or two.
pub(crate) fn line_end_of(text: &str) -> Option<&'static str> {
    ["\r\n", "\n"]
        .into_iter()
        .find(|line_end| text.ends_with(line_end))
}

/// `text` in place of the whole lines `taken`, ending as those did. Where they end with a line end, `text` has the
/// one it brings, or else `line_end`: `x` in place of `abc\n` is `x\n`, and so is `x\n`. Where they end the
/// block's text with none, it has none: `x\n` in place of `b` in `a\nb` is `x`.
pub(crate) fn as_whole_lines(text: String, taken: &str, line_end: &str) -> String {
    if line_end_of(taken).is_none() {
        without_the_last_line_end(text)
    } else if line_end_of(&text).is_some() {
        text
    } else {
        text + line_end
    }
}

/// `text` less its last line end: `\na\n` is `\na`. That of an empty line stays, as it is all there is of that
/// line.
pub(crate) fn without_the_last_line_end(mut text: String) -> String {
    let line_end = line_end_of(&text).unwrap_or_default();
    let up_to_it = &text[..text.len() - line_end.len()];
    if !up_to_it.is_empty() && !up_to_it.ends_with('\n') {
        text.truncate(up_to_it.len());
    }
    text
}
