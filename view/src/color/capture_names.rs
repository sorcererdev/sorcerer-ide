//! The names a grammar's highlight query gives what it captures, such as `function.method`, and
//! the color each name stands for.

use crate::color::colors::Color;

/// The listed capture names and their colors. Every other name takes the color of its longest
/// start in this list, counted in whole parts between dots.
const LISTED: [(&str, Color); 32] = [
    ("attribute", Color::Attribute),
    ("boolean", Color::Constant),
    ("comment", Color::Comment),
    ("comment.documentation", Color::DocComment),
    ("constant", Color::Constant),
    ("constructor", Color::Type),
    ("escape", Color::Escape),
    ("function", Color::Function),
    ("function.definition", Color::Definition),
    ("function.macro", Color::Macro),
    ("keyword", Color::Keyword),
    ("keyword.control", Color::Control),
    ("label", Color::Label),
    ("module", Color::Module),
    ("number", Color::Number),
    ("operator", Color::Operator),
    ("property", Color::Property),
    ("punctuation", Color::Punctuation),
    ("punctuation.special", Color::Operator),
    ("string", Color::Text),
    ("string.escape", Color::Escape),
    ("string.special.key", Color::Property),
    ("text.literal", Color::Text),
    ("text.reference", Color::Label),
    ("text.title", Color::Heading),
    ("text.uri", Color::Text),
    ("type", Color::Type),
    ("type.builtin", Color::BuiltInType),
    ("type.definition", Color::TypeDefinition),
    ("type.variant", Color::Variant),
    ("variable.builtin", Color::Myself),
    ("variable.parameter", Color::Parameter),
];

/// The color of the capture name `name`: the color of its longest start in the list, counted in
/// whole parts between dots. A name with no listed start gives `None`, and its text is left to
/// the captures around it.
///
/// `function.method` starts with the listed `function`, so it is a function. `string.special.key`
/// is listed itself, so it is a property though `string` is text. `functional` does not start
/// with the whole part `function`, and gives `None`.
///
/// ```
/// use sorcerer_ide_view::color::Color;
/// use sorcerer_ide_view::color::capture_names::color_of_capture;
/// assert_eq!(color_of_capture("function.method"), Some(Color::Function));
/// assert_eq!(color_of_capture("string.special.key"), Some(Color::Property));
/// assert_eq!(color_of_capture("functional"), None);
/// ```
pub fn color_of_capture(name: &str) -> Option<Color> {
    LISTED
        .iter()
        .filter(|(listed, _)| starts_with_whole_parts(name, listed))
        .max_by_key(|(listed, _)| listed.len())
        .map(|(_, color)| *color)
}

/// Whether `name` is `start` or begins with `start` and then a dot.
fn starts_with_whole_parts(name: &str, start: &str) -> bool {
    name.strip_prefix(start)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}
