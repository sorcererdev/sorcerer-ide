//! Following a place in a block's text through the edits that others make to it.

use sorcerer_ide::protocol::messages::{WireBlockChange, WireEdit};

use crate::selections::position::Position;

/// Where text put exactly at a place leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAtThePlace {
    /// The place stays before the text: somebody else typed it.
    GoesAfterIt,
    /// The place moves on past the text: it was typed there.
    GoesBeforeIt,
}

/// `byte` after `edits`, each measured in what the one before left. Inside removed text it goes to
/// where that text was; `GoesBeforeIt` then also puts it past what came in its place.
///
/// With `xy` in place of the bytes 10 to 14, byte 9 stays, 14 becomes 12 and 20 becomes 18. Bytes
/// 10 and 12 become 10 with `GoesAfterIt`, and 12 with `GoesBeforeIt`.
pub fn byte_after(byte: usize, edits: &[WireEdit], at_it: TextAtThePlace) -> usize {
    edits
        .iter()
        .fold(byte, |byte, edit| byte_after_one(byte, edit, at_it))
}

fn byte_after_one(byte: usize, edit: &WireEdit, at_it: TextAtThePlace) -> usize {
    let (start, end) = edit.range;
    let moved_on = |byte: usize| start + edit.text.len() + (byte - end);
    match at_it {
        _ if byte < start => byte,
        TextAtThePlace::GoesBeforeIt => moved_on(byte.max(end)),
        TextAtThePlace::GoesAfterIt if byte == start || byte < end => start,
        TextAtThePlace::GoesAfterIt => moved_on(byte),
    }
}

/// `position` after `changes`, of which those to other blocks do not move it. Each change is
/// measured in what the one before left.
pub fn position_after(
    position: Position,
    changes: &[WireBlockChange],
    at_it: TextAtThePlace,
) -> Position {
    let byte = changes
        .iter()
        .filter(|change| change.block == position.block)
        .fold(position.byte, |byte, change| {
            byte_after(byte, &change.edits, at_it)
        });
    Position { byte, ..position }
}
