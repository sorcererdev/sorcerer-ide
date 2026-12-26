//! The names a grammar's highlight query gives what it captures, such as `function.method`, and
//! the colour each name stands for.

use crate::colour::colours::Colour;

/// The listed capture names and their colours. Every other name takes the colour of its longest
/// start in this list, counted in whole parts between dots.
const LISTED: [(&str, Colour); 20] = [
    ("attribute", Colour::Attribute),
    ("boolean", Colour::Constant),
    ("comment", Colour::Comment),
    ("constant", Colour::Constant),
    ("constructor", Colour::Type),
    ("escape", Colour::Constant),
    ("function", Colour::Function),
    ("keyword", Colour::Keyword),
    ("number", Colour::Number),
    ("operator", Colour::Operator),
    ("property", Colour::Property),
    ("punctuation", Colour::Punctuation),
    ("string", Colour::Text),
    ("string.escape", Colour::Constant),
    ("string.special.key", Colour::Property),
    ("text.literal", Colour::Text),
    ("text.title", Colour::Heading),
    ("text.uri", Colour::Text),
    ("type", Colour::Type),
    ("variable.builtin", Colour::Keyword),
];

/// The colour of the capture name `name`: the colour of its longest start in the list, counted in
/// whole parts between dots. A name with no listed start gives `None`, and its text is left to
/// the captures around it.
///
/// `function.method` starts with the listed `function`, so it is a function. `string.special.key`
/// is listed itself, so it is a property though `string` is text. `functional` does not start
/// with the whole part `function`, and gives `None`.
///
/// ```
/// use sorcerer_ide_view::colour::Colour;
/// use sorcerer_ide_view::colour::capture_names::colour_of_capture;
/// assert_eq!(colour_of_capture("function.method"), Some(Colour::Function));
/// assert_eq!(colour_of_capture("string.special.key"), Some(Colour::Property));
/// assert_eq!(colour_of_capture("functional"), None);
/// ```
pub fn colour_of_capture(name: &str) -> Option<Colour> {
    LISTED
        .iter()
        .filter(|(listed, _)| starts_with_whole_parts(name, listed))
        .max_by_key(|(listed, _)| listed.len())
        .map(|(_, colour)| *colour)
}

/// Whether `name` is `start` or begins with `start` and then a dot.
fn starts_with_whole_parts(name: &str, start: &str) -> bool {
    name.strip_prefix(start)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}
