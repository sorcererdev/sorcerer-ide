//! The color of code: what a stretch of text is, so the window can paint it, behind a trait so
//! that the source of color can change.

use std::ops::Range;

/// What a stretch of code is, for painting. `Text` is a string of the code, such as `"main"`;
/// `Plain` is everything no other color claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Plain,
    /// `fn`, `pub`, `let`: every keyword that is not `Control`.
    Keyword,
    /// A keyword that says where the program goes next: `if`, `match`, `for`, `return`.
    Control,
    /// The word `self`.
    Myself,
    Text,
    /// A part of a string that stands for another character, such as `\n`.
    Escape,
    Comment,
    /// A comment that documents what is below it, such as `/// A clock.`
    DocComment,
    Type,
    /// A type of the language itself, such as `usize`.
    BuiltInType,
    /// One of the values of an enum, such as `Some` and `Ordering::Less`.
    Variant,
    /// A part of a path that holds other names: `std` and `time` in `std::time::SystemTime`.
    Module,
    /// The name of a function where it is defined.
    Definition,
    /// The name of a type where it is defined: `Theme` in `struct Theme`, and not in `-> Theme`.
    TypeDefinition,
    /// The name of a function where it is called.
    Function,
    Macro,
    /// The name of a parameter where it is declared.
    Parameter,
    Number,
    Constant,
    Property,
    /// The name of a lifetime, such as `static`, and other names that mark a place.
    Label,
    Operator,
    Punctuation,
    Attribute,
    Heading,
}

/// One colored stretch of a text: its bytes, counted from the start of that text, and its
/// color. In `fn now()`, the keyword `fn` is bytes `0..2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub bytes: Range<usize>,
    pub color: Color,
}

/// A source of color for the view's copy.
pub trait Colors: Send {
    /// The colored stretches of `text`, a file's or a part of one, in order and never
    /// overlapping. Bytes in no span are `Color::Plain`.
    fn color(&self, file: &str, text: &str) -> Vec<Span>;
}

/// Color that gives no spans, so every byte is `Color::Plain`: for tests, and for a view that
/// shows text without color.
///
/// ```
/// use sorcerer_ide_view::color::colors::{Colors, NoColors};
/// assert!(NoColors.color("src/platform/adapters/fixed_clock.rs", "fn now()").is_empty());
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct NoColors;

impl Colors for NoColors {
    fn color(&self, _file: &str, _text: &str) -> Vec<Span> {
        Vec::new()
    }
}
