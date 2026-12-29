//! A stretch of a file's bytes, and what one edit of the file does to it.

use std::cmp::{max, min};
use std::ops::Range;

use crate::kernel::edit::Edit;

use super::block_change::BlockEdit;

/// Where an edit was typed, as one stretch sees it. It says what the bytes do not say:
/// whose text it is that is put exactly at the stretch's first or last byte, as two stretches
/// may touch there. A text typed in the stretch also makes its edges count as kept (see
/// `has_a_text_typed_in_it`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Whether both edges of a stretch are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edges {
    /// Every change left both in bytes that it kept exactly, or a text was typed in the stretch since the
    /// last one that did not.
    Kept,
    /// A guessed edit reached over an edge, or held the whole stretch. The stretch goes on through the
    /// changes all the same, and may be at the wrong place.
    Guessed,
}

/// What the guesses of one change did to a stretch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guess {
    /// None diffed a byte of it.
    Elsewhere,
    /// One diffed some of the stretch and nothing else.
    Inside,
    /// One reached over an edge, or held the whole stretch. `places_taken` are the places in the stretch before
    /// the change that lost the bytes on both sides, counted from its first byte.
    HeldOrCrossed { places_taken: Vec<Range<usize>> },
}

impl Guess {
    /// What is known of the stretch's edges after the change.
    pub fn edges(&self) -> Edges {
        match self {
            Guess::Elsewhere | Guess::Inside => Edges::Kept,
            Guess::HeldOrCrossed { .. } => Edges::Guessed,
        }
    }
}

/// What the guesses among `edits`, one change, did to `stretch`. The stretch is measured in the
/// text before the change, as is what a guessed edit diffed.
///
/// The disk's change of a whole file is a guess over all of it, so it holds the stretch
/// `986..1044` and every other. An agent that replaces the node `990..1043` guesses inside that
/// stretch.
///
/// A stretch with no bytes is held by a guess when its place is strictly inside what was diffed, or when
/// that was the file's whole text, of `length_before` bytes. A guess that ends or begins at its place
/// is elsewhere.
pub fn guess_on(stretch: &Range<usize>, edits: &[Edit], length_before: usize) -> Guess {
    let holds_or_crosses = |edit: &Edit| match edit {
        Edit::Guessed { diffed, .. } => {
            let is_of_the_whole_text = *diffed == (0..length_before);
            let reaches_it = !diffed.is_empty() && overlap(diffed, stretch);
            is_of_the_whole_text || (reaches_it && !is_guessed_inside(edit, stretch))
        }
        Edit::Exact { .. } | Edit::Moved { .. } => false,
    };
    let is_inside = |edit: &Edit| is_guessed_inside(edit, stretch);
    if edits.iter().any(holds_or_crosses) {
        Guess::HeldOrCrossed {
            places_taken: places_inside_what_was_replaced(stretch, edits),
        }
    } else if edits.iter().any(is_inside) {
        Guess::Inside
    } else {
        Guess::Elsewhere
    }
}

/// The places in `stretch` that are strictly inside bytes that one of `edits` replaced, counted from its first
/// byte in the text before all of them.
///
/// In `986..1044`, `x` in place of `1040..1046` takes the places 1,041 to 1,044, the stretch's end with them:
/// `55..59`. A key at 1,040 is still beside the byte 1,039, and its place is not taken.
fn places_inside_what_was_replaced(stretch: &Range<usize>, edits: &[Edit]) -> Vec<Range<usize>> {
    let places = replaced_in_the_text_before(edits).into_iter();
    let in_the_stretch = places.filter_map(|replaced| {
        let first = max(replaced.start + 1, stretch.start);
        let end = min(replaced.end, stretch.end + 1);
        (first < end).then(|| first - stretch.start..end - stretch.start)
    });
    in_the_stretch.collect()
}

/// What each of `edits` replaced, in the text before all of them. They are in order from the top.
fn replaced_in_the_text_before(edits: &[Edit]) -> Vec<Range<usize>> {
    let (mut put_in, mut taken_out) = (0, 0);
    let ranges = edits.iter().map(|edit| {
        let replaced = edit.replaced();
        let start = replaced.start + taken_out - put_in;
        put_in += edit.inserted().len();
        taken_out += replaced.len();
        start..start + replaced.len()
    });
    ranges.collect()
}

/// Whether one of `edits` puts a text in the stretch that was typed there. `typed_in` says where each was
/// typed, in the same order, and one that is missing was typed elsewhere. Bytes only taken out are no text.
pub fn has_a_text_typed_in_it(edits: &[Edit], typed_in: &[TypedIn]) -> bool {
    let mut with_where = edits.iter().zip(typed_in);
    with_where
        .any(|(edit, typed_in)| *typed_in == TypedIn::ThisStretch && !edit.inserted().is_empty())
}

/// Whether `edit` was worked out by a diff of some of the stretch and of nothing else. Its text is then
/// inside the stretch, also at the very edge: an agent that puts a doc comment above a function at the
/// start of a line puts it at the first byte of that function's block.
pub fn is_guessed_inside(edit: &Edit, stretch: &Range<usize>) -> bool {
    let Edit::Guessed { diffed, .. } = edit else {
        return false;
    };
    let is_within = stretch.start <= diffed.start && diffed.end <= stretch.end;
    !diffed.is_empty() && is_within && diffed != stretch
}

/// Whether the two share a byte, or one that has no bytes is strictly inside the other. `986..1044` and
/// `1044..1046` do not overlap, nor does `986..986` with either of them; `990..990` does with the first.
pub fn overlap(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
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
