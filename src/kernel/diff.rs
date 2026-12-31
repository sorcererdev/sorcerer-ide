//! Diff: the change that takes one text to another when nobody saw the edits happen, such as
//! after a `git pull`. Every edit it gives is marked as a guess.

use std::ops::Range;

use similar::{Algorithm, DiffTag, capture_diff_slices};

use super::edit::{Change, Edit};
use super::text::{Text, TextError};

/// A piece of the old text and what replaces it. The range is in the old text.
struct Replacement {
    range: Range<usize>,
    text: String,
}

/// The change that takes `old` to `new`, found by comparing lines first and then characters
/// inside each block of lines that changed. Every edit is `Guessed`, and the diffed range is the
/// whole old text.
///
/// Given the example file and a teammate's text that adds `: cents` after the suite name and a
/// test of 91 bytes between the two tests, the change is "insert `: cents` at 59, then insert
/// the test at 157" (150 plus the 7 bytes the first edit added). Whether the new test went in
/// before or after the blank line between the tests cannot be known from the two texts; the diff
/// picks one, which is why it is a guess.
///
/// ```
/// use sorcerer_ide::kernel::diff::diff;
/// use sorcerer_ide::kernel::edit::Edit;
/// use sorcerer_ide::kernel::text::Text;
///
/// let change = diff(&Text::new("one\ntwo\n"), &Text::new("one\ntwo\nthree\n"));
/// assert_eq!(
///     change.edits,
///     [Edit::Guessed { range: 8..8, text: "three\n".to_string(), diffed: 0..8 }]
/// );
/// ```
pub fn diff(old: &Text, new: &Text) -> Change {
    let whole = 0..old.len();
    guessed_change(&old.to_string(), whole, &new.to_string())
}

/// The change that replaces `range` of `old` with `with`, diffed inside that range only. Bytes
/// outside the range are not compared, so a caller that names the range keeps them as seen. Every
/// edit is `Guessed`, and the diffed range is `range`.
///
/// A range that is out of the text or splits a character is refused.
///
/// ```
/// use sorcerer_ide::kernel::diff::diff_within;
/// use sorcerer_ide::kernel::text::Text;
///
/// let old = Text::new("a 4.2 b 4.2 c");
/// let change = diff_within(&old, 2..11, "4.25 b 4.25").unwrap();
/// assert_eq!(change.edits.len(), 2);
/// ```
pub fn diff_within(old: &Text, range: Range<usize>, with: &str) -> Result<Change, TextError> {
    old.slice(range.clone())?;
    Ok(guessed_change(&old.to_string(), range, with))
}

/// Which lines of `old` go and what comes in their place, to make `new` of it: each stretch of whole lines by its bytes in
/// `old`, down the text. Lines that only come have an empty range. Nothing is said of what is the same.
///
/// ```
/// use sorcerer_ide::kernel::diff::lines_replaced;
///
/// let replaced = lines_replaced("one\ntwo\n", "one\n2\n");
/// assert_eq!(replaced, [(4..8, "2\n".to_string())]);
/// ```
pub fn lines_replaced(old: &str, new: &str) -> Vec<(Range<usize>, String)> {
    let pieces = compare(old, new, Granularity::Lines);
    let replacements = pieces.iter().map(|piece| piece.as_replacement(new));
    replacements.map(|one| (one.range, one.text)).collect()
}

fn guessed_change(old: &str, range: Range<usize>, with: &str) -> Change {
    let replacements = line_replacements(&old[range.clone()], with);
    Change {
        edits: in_the_order_applied(replacements, &range),
    }
}

/// Edits in order from the start, each offset moved by what the edits before it added or took.
fn in_the_order_applied(replacements: Vec<Replacement>, diffed: &Range<usize>) -> Vec<Edit> {
    let mut grown: isize = 0;
    let mut edits = Vec::with_capacity(replacements.len());
    for replacement in replacements {
        let start = replacement.range.start + diffed.start;
        let end = replacement.range.end + diffed.start;
        let range = start.saturating_add_signed(grown)..end.saturating_add_signed(grown);
        grown += replacement.text.len() as isize - (end - start) as isize;
        edits.push(Edit::Guessed {
            range,
            text: replacement.text,
            diffed: diffed.clone(),
        });
    }
    edits
}

/// Compare lines. A block of old lines replaced by a block of new lines is then compared
/// character by character.
fn line_replacements(old: &str, new: &str) -> Vec<Replacement> {
    let pieces = compare(old, new, Granularity::Lines);
    pieces
        .into_iter()
        .flat_map(|piece| match piece.tag {
            DiffTag::Replace => in_characters(old, new, &piece),
            _ => vec![piece.as_replacement(new)],
        })
        .collect()
}

fn in_characters(old: &str, new: &str, piece: &Piece) -> Vec<Replacement> {
    let old_block = &old[piece.old.clone()];
    let new_block = &new[piece.new.clone()];
    compare(old_block, new_block, Granularity::Characters)
        .into_iter()
        .map(|inner| Replacement {
            range: inner.old.start + piece.old.start..inner.old.end + piece.old.start,
            text: new_block[inner.new].to_string(),
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Granularity {
    Lines,
    Characters,
}

/// A stretch of the old text and the stretch of the new text that replaces it, in bytes.
struct Piece {
    tag: DiffTag,
    old: Range<usize>,
    new: Range<usize>,
}

impl Piece {
    fn as_replacement(&self, new: &str) -> Replacement {
        Replacement {
            range: self.old.clone(),
            text: new[self.new.clone()].to_string(),
        }
    }
}

/// The stretches where the two texts differ, in order, in bytes. There is no deadline: the
/// kernel reads no clock, so the answer depends only on the two texts.
fn compare(old: &str, new: &str, granularity: Granularity) -> Vec<Piece> {
    let old_tokens = tokens(old, granularity);
    let new_tokens = tokens(new, granularity);
    let old_starts = offsets(&old_tokens);
    let new_starts = offsets(&new_tokens);
    capture_diff_slices(Algorithm::Myers, &old_tokens, &new_tokens)
        .iter()
        .map(|op| op.as_tag_tuple())
        .filter(|(tag, _, _)| *tag != DiffTag::Equal)
        .map(|(tag, old_items, new_items)| Piece {
            tag,
            old: old_starts[old_items.start]..old_starts[old_items.end],
            new: new_starts[new_items.start]..new_starts[new_items.end],
        })
        .collect()
}

/// The text cut into lines (each keeping its line end, `\n` or `\r\n`) or into characters.
fn tokens(text: &str, granularity: Granularity) -> Vec<&str> {
    match granularity {
        Granularity::Lines => text.split_inclusive('\n').collect(),
        Granularity::Characters => text
            .char_indices()
            .map(|(start, character)| &text[start..start + character.len_utf8()])
            .collect(),
    }
}

/// Where each token starts, and the end of the last: one more than there are tokens.
fn offsets(tokens: &[&str]) -> Vec<usize> {
    let starts = tokens.iter().scan(0, |at, token| {
        let start = *at;
        *at += token.len();
        Some(start)
    });
    let total: usize = tokens.iter().map(|token| token.len()).sum();
    starts.chain(std::iter::once(total)).collect()
}
