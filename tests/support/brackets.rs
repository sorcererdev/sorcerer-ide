//! Trees written by hand, for tests that need a small tree of known shape.

use std::ops::Range;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::{Parse, Tree};

/// A tree written by hand: the string is the text, each bracket pair is a node whose kind is
/// the word after `(`. `brackets("(call (name) (args (name)))")` has five nodes with the file:
/// `file` and `call` over 0..27, `name` over 6..12, `args` over 13..26 and `name` over 19..25.
pub fn brackets(text: &str) -> Tree {
    let spans = bracket_spans(text);
    Tree::build(&Text::new(text), &spans, Parse::Clean).expect("brackets that pair up")
}

/// The (kind, range) of each bracket pair, in the order the pairs open.
fn bracket_spans(text: &str) -> Vec<(&str, Range<usize>)> {
    let mut spans: Vec<(&str, Range<usize>)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (offset, character) in text.char_indices() {
        match character {
            '(' => {
                open.push(spans.len());
                spans.push((word_after(&text[offset + 1..]), offset..offset));
            }
            ')' => {
                let pair = open.pop().expect("a `)` with no `(`");
                spans[pair].1.end = offset + 1;
            }
            _ => {}
        }
    }
    assert!(open.is_empty(), "a `(` with no `)`");
    spans
}

fn word_after(text: &str) -> &str {
    let length = text
        .find(|character: char| !(character.is_alphanumeric() || character == '_'))
        .unwrap_or(text.len());
    &text[..length]
}
