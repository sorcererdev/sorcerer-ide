//! The YAML block scalars that keep the blank lines below them, which no other node of the four
//! languages does.
//!
//! In `run: |+`, `  a`, a blank line and `next: 1`, the `+` makes the value of `run` end with two
//! line ends, where after `|` it ends with one and the blank line is only spacing. The domain takes
//! every blank line between two nodes for spacing: deleting `next` takes the blank line along, and
//! text put after `run` goes above it. Either would change the value of `run`, and no reply would
//! show it.

use super::tidy_spans::Span;

/// Whether a block scalar among the `spans` of the YAML `text` has a blank line below it that is
/// part of its value.
pub fn a_scalar_keeps_a_blank_line(text: &str, spans: &[Span]) -> bool {
    let keeps_one = |(kind, range): &Span| {
        let scalar = text[range.clone()].trim_ascii_end();
        let below = &text[range.start + scalar.len()..];
        kind == "block_scalar" && keeps_the_lines_below(scalar) && has_a_blank_line_next(below)
    };
    spans.iter().any(keeps_one)
}

/// Whether the mark the scalar starts with has a `+`, as `|+`, `>+` and `|2+` have.
fn keeps_the_lines_below(scalar: &str) -> bool {
    let mark = scalar.split_ascii_whitespace().next();
    mark.is_some_and(|mark| mark.contains('+'))
}

/// Whether the line after the one `below` starts on is there and blank.
fn has_a_blank_line_next(below: &str) -> bool {
    let next = below.split_inclusive('\n').nth(1);
    next.is_some_and(|line| line.trim_ascii().is_empty())
}
