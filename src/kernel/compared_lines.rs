//! Two texts beside each other, line by line, for a person who is to see what became of the one.

use similar::{Algorithm, ChangeTag, capture_diff_slices};

/// What became of a line on the way from the old text to the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineIs {
    /// It is in both.
    InBoth,
    /// It is in the new text alone.
    New,
    /// It is in the old text alone.
    Gone,
}

/// One line of the two texts, without its line end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComparedLine<'a> {
    pub is: LineIs,
    pub text: &'a str,
}

/// Every line of `new`, with those of `old` that are gone at the place where they were. Lines that took the place of others
/// stand below them. Two texts that differ in their line ends alone have the same lines.
///
/// ```
/// use sorcerer_ide::kernel::compared_lines::{LineIs, compared_lines};
///
/// let lines = compared_lines("one\ntwo\n", "one\n2\n");
/// let said: Vec<_> = lines.iter().map(|line| (line.is, line.text)).collect();
/// assert_eq!(said, [(LineIs::InBoth, "one"), (LineIs::Gone, "two"), (LineIs::New, "2")]);
/// ```
pub fn compared_lines<'a>(old: &'a str, new: &'a str) -> Vec<ComparedLine<'a>> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let stretches = capture_diff_slices(Algorithm::Myers, &old, &new);
    let lines = stretches
        .iter()
        .flat_map(|one| one.iter_changes(&old, &new));
    lines
        .map(|line| ComparedLine {
            is: match line.tag() {
                ChangeTag::Equal => LineIs::InBoth,
                ChangeTag::Insert => LineIs::New,
                ChangeTag::Delete => LineIs::Gone,
            },
            text: line.value(),
        })
        .collect()
}
