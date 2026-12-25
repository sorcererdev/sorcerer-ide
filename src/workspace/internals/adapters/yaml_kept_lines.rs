//! The YAML block scalars that keep lines of white space below their text as part of their value,
//! which no other node of the four languages does.
//!
//! In `run: |+`, `  a`, a blank line and `next: 1`, the `+` makes the value of `run` end with two
//! line ends, where after `|` it ends with one and the blank line is only spacing. A line of spaces
//! and tabs that goes further than the indent of the text is part of the value even without a `+`.
//! The domain takes every blank line between two nodes for spacing: deleting `next` takes the blank
//! line along, and text put after `run` goes above it. Either would change the value of `run`, and
//! no reply would show it.

use super::tidy_spans::Span;

/// Whether a block scalar among the `spans` of the YAML `text` has a line of white space below it
/// that is part of its value.
pub fn a_scalar_keeps_a_blank_line(text: &str, spans: &[Span]) -> bool {
    let keeps_one = |(kind, range): &Span| {
        let scalar = text[range.clone()].trim_ascii_end();
        let below = &text[range.start + scalar.len()..];
        kind == "block_scalar" && blank_lines_next(below).any(|line| is_kept(scalar, line))
    };
    spans.iter().any(keeps_one)
}

/// The blank lines after the line `below` starts on, up to the first that is not blank.
fn blank_lines_next(below: &str) -> impl Iterator<Item = &str> {
    let next = below.split_inclusive('\n').skip(1);
    next.take_while(|line| line.trim_ascii().is_empty())
}

/// Whether a blank line below `scalar` is part of its value: always after a mark with a `+`, as
/// `|+`, `>+` and `|2+` are, and otherwise when it has more white space than the text's indent.
fn is_kept(scalar: &str, line: &str) -> bool {
    let mark = scalar.split_ascii_whitespace().next().unwrap_or_default();
    let white_space = line.trim_end_matches(['\r', '\n']);
    mark.contains('+') || indent_of(scalar, mark).is_some_and(|indent| white_space.len() > indent)
}

/// The indent of the scalar's text, or `None` when it has none. A mark with a digit, as `|2` is,
/// says that some of the white space is text, so the indent is then taken for 0, which is never too
/// much.
fn indent_of(scalar: &str, mark: &str) -> Option<usize> {
    let lines = scalar.lines().skip(1);
    let least = lines
        .filter(|line| !line.trim_ascii().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()?;
    let is_given = mark.contains(|c: char| c.is_ascii_digit());
    Some(if is_given { 0 } else { least })
}
