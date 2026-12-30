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
pub(crate) fn cut_at_the_end(text: &str, most: usize) -> String {
    match length_within(text, most) {
        length if length == text.len() => text.to_string(),
        length => format!("{}{CUT_OUT}", text[..length].trim_end()),
    }
}

/// How many bytes at the beginning of `text` take `most` columns or less. It is all of `text` where that fits.
pub(crate) fn length_within(text: &str, most: usize) -> usize {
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
