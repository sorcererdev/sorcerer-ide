//! Colours carried over an edit, so that a changed text can be shown before it is coloured again.

use std::ops::Range;

use crate::colour::colours::Span;

/// The one stretch of `old` that `new` replaces, found from the bytes they share at each end, and how long
/// its replacement is. For `fn at()` and `fn xat()` it is `(3..3, 1)`.
///
/// Whatever was done between the two texts, it is one stretch that holds all of it. Both texts can be cut at
/// its ends, as whole characters are replaced: `é` and `è` share their first byte, and the stretch from
/// `aéb` to `aèb` is `(1..3, 2)`. What the two share is counted once: from `aa` to `aaa` the start takes both
/// letters, and the stretch is `(2..2, 1)`.
pub fn replaced_stretch(old: &str, new: &str) -> (Range<usize>, usize) {
    let start = old.floor_char_boundary(count_of_the_same(old.bytes(), new.bytes()));
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let same_at_the_end = count_of_the_same(old_rest.bytes().rev(), new_rest.bytes().rev());
    let end = old_rest.ceil_char_boundary(old_rest.len() - same_at_the_end);
    let kept_at_the_end = old_rest.len() - end;
    (start..start + end, new_rest.len() - kept_at_the_end)
}

/// How many bytes `one` and `other` have in common before the first that differs.
fn count_of_the_same(one: impl Iterator<Item = u8>, other: impl Iterator<Item = u8>) -> usize {
    one.zip(other)
        .take_while(|(one, other)| one == other)
        .count()
}

/// The `spans` of a text after its bytes `replaced` made place for `new_length` others. A span keeps its
/// colour, and changes its length with the edit, when the edit starts after the span's start and ends at or
/// before its end: the new bytes are then in its colour. So a letter typed at the end of a comment, or its
/// last letter deleted, leaves the comment in one colour. A span before the edit stays, and one after it
/// moves. Any other that the edit touches is dropped, so its text is plain. Where two spans meet and
/// something is typed between them, the one before takes it and the other only moves.
///
/// In `fn at()` the `fn` is `0..2` and the `(` is `5..6`. With an `x` typed at the byte 3 they are `0..2` and
/// `6..7`. The comment `// some`, `0..7`, is `0..8` with an `x` typed at the byte 5, and with one typed at
/// the byte 7, its end. The rule is the same for every colour, so an `x` typed right after `fn` is in the
/// keyword's colour. A colour can be wrong like that until the text is coloured again, as it can when a
/// quote typed in a string ends it.
pub fn carried(spans: &[Span], replaced: Range<usize>, new_length: usize) -> Vec<Span> {
    let moved = |byte: usize| byte - replaced.end + replaced.start + new_length;
    let what_is_left_of = |span: &Span| {
        let Range { start, end } = span.bytes;
        let bytes = if start < replaced.start && replaced.end <= end {
            start..moved(end)
        } else if end <= replaced.start {
            start..end
        } else if start >= replaced.end {
            moved(start)..moved(end)
        } else {
            return None;
        };
        Some(Span {
            bytes,
            colour: span.colour,
        })
    };
    spans.iter().filter_map(what_is_left_of).collect()
}
