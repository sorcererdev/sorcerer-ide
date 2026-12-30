//! A text that is looked for, and where it is in another text. The search in the open document and the one over the
//! whole repository both ask here, and both for the lines as they are in the file. So a place that one of them finds is a
//! match for the other too, but for a match in blanks alone that the document does not draw.

use std::ops::Range;

use memchr::{memchr, memchr2, memchr3};

/// A text to look for, which is not empty and is found on one line. In small letters it is found in any case, and
/// with a capital in it the case counts: `time` finds `Time` too, and `Time` finds only itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sought {
    characters: Vec<char>,
    case: Case,
    first_byte: FirstByte,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Any,
    AsTyped,
}

/// The bytes that a match can begin with. Only at those are the letters compared, which is what makes a search
/// over many files fast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstByte {
    Is(u8),
    IsOneOf2(u8, u8),
    IsOneOf3(u8, u8, u8),
    /// The first byte of any character outside ASCII.
    OutsideAscii,
}

impl Sought {
    /// `None` for an empty text, which is nothing to look for.
    pub fn of(text: &str) -> Option<Sought> {
        let case = if text.contains(char::is_uppercase) {
            Case::AsTyped
        } else {
            Case::Any
        };
        let first = text.chars().next()?;
        Some(Sought {
            characters: text.chars().collect(),
            case,
            first_byte: FirstByte::of(first, case),
        })
    }

    /// The bytes of `line` that match, the first first. No two share a character: `aa` is in `aaaa` twice.
    pub fn stretches_in(&self, line: &str) -> impl Iterator<Item = Range<usize>> {
        let mut searched_up_to = 0;
        std::iter::from_fn(move || {
            let found = self.first_in(&line[searched_up_to..])?;
            let stretch = searched_up_to + found.start..searched_up_to + found.end;
            searched_up_to = stretch.end;
            Some(stretch)
        })
    }

    /// The first bytes of `text` that match.
    pub fn first_in(&self, text: &str) -> Option<Range<usize>> {
        self.first_byte.places_in(text).find_map(|start| {
            let length = self.length_at_the_start_of(&text[start..])?;
            Some(start..start + length)
        })
    }

    /// How many bytes at the start of `text` match. It goes letter by letter, as the small form of a letter may
    /// be longer or shorter than the letter: `İ` has two bytes, and its small form three.
    fn length_at_the_start_of(&self, text: &str) -> Option<usize> {
        let mut left = text.chars();
        let mut sought = self.characters.iter();
        let is_there =
            sought.all(|character| left.next().is_some_and(|one| self.is(one, *character)));
        is_there.then(|| text.len() - left.as_str().len())
    }

    fn is(&self, one: char, sought: char) -> bool {
        match self.case {
            Case::AsTyped => one == sought,
            Case::Any if one.is_ascii() && sought.is_ascii() => one.eq_ignore_ascii_case(&sought),
            Case::Any => one.to_lowercase().eq(sought.to_lowercase()),
        }
    }
}

impl FirstByte {
    /// Of a match whose first character is looked for as `first`.
    ///
    /// The Kelvin sign is the one character outside ASCII whose small form is an ASCII letter, the `k`. So its
    /// first byte can begin a match of `k` too.
    fn of(first: char, case: Case) -> FirstByte {
        const KELVIN_SIGN: char = '\u{212a}';
        match (case, u8::try_from(first)) {
            (Case::AsTyped, _) => FirstByte::Is(first_byte_of(first)),
            (Case::Any, Ok(b'k')) => FirstByte::IsOneOf3(b'k', b'K', first_byte_of(KELVIN_SIGN)),
            (Case::Any, Ok(letter)) if letter.is_ascii_alphabetic() => {
                FirstByte::IsOneOf2(letter, letter.to_ascii_uppercase())
            }
            (Case::Any, Ok(sign)) if sign.is_ascii() => FirstByte::Is(sign),
            (Case::Any, _) => FirstByte::OutsideAscii,
        }
    }

    /// Where such a byte is in `text`, the first first. Each place is the start of a character.
    fn places_in(self, text: &str) -> impl Iterator<Item = usize> {
        let mut searched_up_to = 0;
        std::iter::from_fn(move || {
            let place = searched_up_to + self.first_in(&text.as_bytes()[searched_up_to..])?;
            searched_up_to = place + 1;
            Some(place)
        })
    }

    fn first_in(self, bytes: &[u8]) -> Option<usize> {
        match self {
            FirstByte::Is(byte) => memchr(byte, bytes),
            FirstByte::IsOneOf2(one, other) => memchr2(one, other, bytes),
            FirstByte::IsOneOf3(one, other, third) => memchr3(one, other, third, bytes),
            FirstByte::OutsideAscii => bytes.iter().position(|byte| begins_outside_ascii(*byte)),
        }
    }
}

fn first_byte_of(character: char) -> u8 {
    let mut bytes = [0; 4];
    character.encode_utf8(&mut bytes);
    bytes[0]
}

/// Whether a character of 2 bytes or more begins with `byte`. The bytes behind its first are all below 0xC0.
fn begins_outside_ascii(byte: u8) -> bool {
    byte >= 0xc0
}
