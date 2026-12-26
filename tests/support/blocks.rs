//! What the tests of blocks check a document against: a copy brought up to date by the edits told,
//! and where two blocks lie in their file.

use std::ops::Range;

use sorcerer_ide::documents::{BlockEdit, BlockNow};

/// `text` with `edits` applied in order.
pub fn after_edits(text: &str, edits: &[BlockEdit]) -> String {
    edits.iter().fold(text.to_string(), |mut text, edit| {
        text.replace_range(edit.range.clone(), &edit.text);
        text
    })
}

/// Whether `whole` has the text of `above` on its lines, and after its last byte the text of
/// `below` on its own.
pub fn one_above_the_other(whole: &str, above: &BlockNow, below: &BlockNow) -> bool {
    let places = |block: &BlockNow| -> Vec<Range<usize>> {
        whole
            .char_indices()
            .map(|(at, _)| at)
            .chain([whole.len()])
            .filter(|at| whole[*at..].starts_with(&block.text))
            .filter(|at| 1 + whole[..*at].matches('\n').count() == block.lines.0)
            .map(|at| at..at + block.text.len())
            .collect()
    };
    let below = places(below);
    places(above)
        .iter()
        .any(|above| below.iter().any(|below| above.end <= below.start))
}
