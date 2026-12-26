//! A stretch of a file's bytes, and what one edit of the file does to it.

use std::cmp::{max, min};
use std::ops::Range;

use crate::kernel::edit::Edit;

use super::block_change::BlockEdit;

/// Where an edit was typed, as one stretch sees it. It decides one thing, which the bytes do not
/// say: whose text it is that is put exactly at the stretch's first or last byte, as two stretches
/// may touch there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    dead_code,
    reason = "`follow_changes` knows only edits made elsewhere; what types in blocks, and takes that \
              back, says the other two"
)]
pub enum TypedIn {
    /// In this stretch: the text is inside it.
    ThisStretch,
    /// In a stretch above this one: the text is outside, and this stretch moves on past it. It
    /// matters when both are empty, at the same byte.
    AStretchAbove,
    /// In a stretch below, or not in the document at all: the text is outside. At its first byte
    /// the stretch moves on past the text, at its last byte it stays, and so does one with no bytes.
    Elsewhere,
}

/// Where the bytes that an edit replaces lie, as the stretch sees them.
enum Lies {
    Before,
    Inside,
    After,
    /// Partly in the stretch and partly outside it, or all around it.
    Across,
}

/// The stretch after `edit`, and the part of the edit that is inside the stretch, if any is.
/// `stretch` and the edit's range are both measured in the text before the edit.
///
/// For the stretch `986..1044`:
///
/// - 3 bytes put in at 880 move it to `989..1047`, with no edit inside;
/// - `(` put in at 1,037 makes it `986..1045`, with `51..51 "("` inside;
/// - `x` in place of `1040..1046` leaves `986..1040`, with `54..58 ""` inside: the `x` is outside;
/// - `x` put in at 1,044 is inside when it was typed in this stretch, and outside otherwise.
///
/// A stretch with no bytes left keeps its place, as an empty range.
pub fn through_edit(
    stretch: &Range<usize>,
    edit: &Edit,
    typed_in: TypedIn,
) -> (Range<usize>, Option<BlockEdit>) {
    let replaced = edit.replaced();
    let text = edit.inserted();
    match lies(&replaced, stretch, typed_in) {
        Lies::After => (stretch.clone(), None),
        Lies::Before => {
            let start = stretch.start - replaced.len() + text.len();
            (start..start + stretch.len(), None)
        }
        Lies::Inside => {
            let end = stretch.end - replaced.len() + text.len();
            let inside = counted_from(stretch.start, &replaced, text);
            (stretch.start..end, Some(inside))
        }
        Lies::Across => without_the_part_inside(stretch, &replaced, text.len()),
    }
}

fn lies(replaced: &Range<usize>, stretch: &Range<usize>, typed_in: TypedIn) -> Lies {
    let put_at_the_start = replaced.is_empty() && replaced.start == stretch.start;
    let put_at_the_end = replaced.is_empty() && replaced.start == stretch.end;
    match typed_in {
        TypedIn::ThisStretch if put_at_the_start || put_at_the_end => Lies::Inside,
        TypedIn::AStretchAbove if put_at_the_start => Lies::Before,
        _ if replaced.start >= stretch.end => Lies::After,
        _ if replaced.end <= stretch.start => Lies::Before,
        _ if stretch.start <= replaced.start && replaced.end <= stretch.end => Lies::Inside,
        _ => Lies::Across,
    }
}

/// The stretch without its bytes in `replaced`, which reaches out of it. The new text, of
/// `text_len` bytes, is outside: before the stretch when `replaced` starts before it, else after.
fn without_the_part_inside(
    stretch: &Range<usize>,
    replaced: &Range<usize>,
    text_len: usize,
) -> (Range<usize>, Option<BlockEdit>) {
    let taken = max(replaced.start, stretch.start)..min(replaced.end, stretch.end);
    let start = if replaced.start < stretch.start {
        replaced.start + text_len
    } else {
        stretch.start
    };
    let left = stretch.len() - taken.len();
    let inside = (!taken.is_empty()).then(|| counted_from(stretch.start, &taken, ""));
    (start..start + left, inside)
}

/// The edit that puts `text` in place of `replaced`, counted from the byte `start`.
fn counted_from(start: usize, replaced: &Range<usize>, text: &str) -> BlockEdit {
    BlockEdit {
        range: replaced.start - start..replaced.end - start,
        text: text.to_string(),
    }
}
