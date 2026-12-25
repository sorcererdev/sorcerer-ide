//! The colour of code: what a stretch of text is, so the window can paint it, behind a trait so
//! that the source of colour can change.

use std::ops::Range;

/// What a stretch of code is, for painting. `Text` is a string of the code, such as `"main"`;
/// `Plain` is everything no other colour claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Colour {
    Plain,
    Keyword,
    Text,
    Comment,
    Type,
    Function,
    Number,
    Constant,
    Property,
    Operator,
    Punctuation,
    Attribute,
    Heading,
}

/// One coloured stretch of a text: its bytes, counted from the start of that text, and its
/// colour. In `fn now()`, the keyword `fn` is bytes `0..2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub bytes: Range<usize>,
    pub colour: Colour,
}

/// A source of colour for the view's copy.
pub trait Colours: Send {
    /// The coloured stretches of `text`, a file's or a part of one, in order and never
    /// overlapping. Bytes in no span are `Colour::Plain`.
    fn colour(&self, file: &str, text: &str) -> Vec<Span>;
}

/// Colour that gives no spans, so every byte is `Colour::Plain`: for tests, and for a view that
/// shows text without colour.
///
/// ```
/// use sorcerer_ide_view::colour::colours::{Colours, NoColours};
/// assert!(NoColours.colour("src/platform/adapters/fixed_clock.rs", "fn now()").is_empty());
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct NoColours;

impl Colours for NoColours {
    fn colour(&self, _file: &str, _text: &str) -> Vec<Span> {
        Vec::new()
    }
}
