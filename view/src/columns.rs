//! Cutting a text to the columns it takes in the window. A character of Chinese or Japanese takes two, and an accent on a
//! character of its own takes none.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// What stands for what is cut out of a text.
const CUT_OUT: &str = "...";

/// `text`, or where it takes more than `most` columns its beginning and its end: `abc...xyz` with 9 at most.
pub(crate) fn cut_in_the_middle(text: &str, most: usize) -> String {
    if text.width() <= most {
        return text.to_string();
    }
    let kept = most - CUT_OUT.len();
    let at_the_end = kept / 2;
    let beginning = &text[..length_within(text, kept - at_the_end)];
    let end = &text[start_within(text, at_the_end)..];
    format!("{beginning}{CUT_OUT}{end}")
}

/// `text`, or where it takes more than `most` columns its beginning, with dots behind that.
pub(crate) fn cut_at_the_end(text: &str, most: usize) -> Cut {
    let within = &text[..length_within(text, most)];
    if within.len() == text.len() {
        return Cut {
            text: text.to_string(),
            kept: text.len(),
        };
    }
    let kept = within.trim_end();
    Cut {
        text: format!("{kept}{CUT_OUT}"),
        kept: kept.len(),
    }
}

/// `text`, or where it takes more than `most` columns its beginning with a `…`, which take no more than that together:
/// `impl Clock for F…` with 17 at most.
pub(crate) fn cut_to_fit(text: &str, most: usize) -> String {
    if text.width() <= most {
        return text.to_string();
    }
    let within = length_within(text, most.saturating_sub(1));
    let mark = if most == 0 { "" } else { "…" };
    format!("{}{mark}", &text[..within])
}

/// `text` with blanks behind it, so that it takes `columns` columns. One that takes more is given as it is.
pub(crate) fn filled_up_to(text: &str, columns: usize) -> String {
    let blanks = columns.saturating_sub(text.width());
    format!("{text}{}", " ".repeat(blanks))
}

/// A text whose end may be cut out: `one...` of `one two`, of which 3 bytes are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cut {
    /// With the dots, where something is cut out.
    pub(crate) text: String,
    /// How many bytes of the whole text it begins with.
    pub(crate) kept: usize,
}

/// How many bytes at the beginning of `text` take `most` columns or less. It is all of `text` where that fits.
fn length_within(text: &str, most: usize) -> usize {
    let characters = text.chars();
    characters_within(characters, most)
}

/// The byte from which on the end of `text` takes `most` columns or less.
fn start_within(text: &str, most: usize) -> usize {
    text.len() - characters_within(text.chars().rev(), most)
}

/// The length in bytes of the first of `characters`, as many as take `most` columns or less.
fn characters_within(characters: impl Iterator<Item = char>, most: usize) -> usize {
    let so_far = characters.scan((0, 0), |(columns, bytes), character| {
        *columns += character.width().unwrap_or(0);
        *bytes += character.len_utf8();
        Some((*columns, *bytes))
    });
    let fitting = so_far.take_while(|(columns, _)| *columns <= most);
    fitting.last().map_or(0, |(_, bytes)| bytes)
}
