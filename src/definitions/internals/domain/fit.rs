//! How well a name has the letters that a person typed, and which of its letters those are.

use std::iter;
use std::ops::Range;

/// The most letters that one typed word may have. A longer one is in no name.
const MOST_LETTERS: usize = 127;

/// How well a name has the letters of a typed word, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// They are the whole name: `now` for `now`.
    Whole,
    /// The name starts with them: `now` for `now_or_never`.
    Start,
    /// They are the starts of some of its words, in order: `now` for `run_now`, and `fc` for `fixed_clock` and
    /// `FixedClock`.
    StartsOfWords,
    /// They stand in it as one stretch: `now` for `unknown`.
    OneStretch,
    /// They stand in it in order, apart: `now` for `narrow`.
    Apart,
}

/// How well a name has the letters, and how many characters it has: of two that fit as well the shorter comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fitted {
    pub fit: Fit,
    pub characters: usize,
}

/// One word that a person typed, ready to be looked for in many names.
///
/// A small letter is found in any case, and a capital only as itself: `now` finds `Now`, and `Now` does not find `now`.
///
/// A word is looked for in one pass over a name, in all five ways at once. For each way there is a set of numbers, one bit
/// each: `n` is in it when the first `n` letters are found in that way. A list of 200,000 names is gone through for each
/// key, and this is what makes that fast.
pub struct TypedWord {
    letters: Vec<char>,
    /// For each ASCII character the letters that it is found for: bit 2 is set where that is the third.
    for_ascii: [u128; 128],
}

/// A character of a name.
struct Character {
    bytes: Range<usize>,
    /// The letters that it is found for, one bit each.
    found_for: u128,
    starts_a_word: bool,
}

impl TypedWord {
    pub fn new(word: &str) -> TypedWord {
        let letters: Vec<char> = word.chars().collect();
        let for_ascii = std::array::from_fn(|code| letters_found_by(&letters, code as u8 as char));
        TypedWord { letters, for_ascii }
    }

    /// How well `name` has the letters, or `None` where it does not have them all in order.
    pub fn fitted_in(&self, name: &str) -> Option<Fitted> {
        let all = self.all_letters()?;
        let mut found = Found::nothing_yet();
        let mut characters = 0;
        for character in self.characters_of(name) {
            found.go_on(&character);
            characters += 1;
        }
        let fit = found.fit_of(all)?;
        Some(Fitted { fit, characters })
    }

    /// Whether `name` has the letters, in any of the five ways.
    pub fn is_in(&self, name: &str) -> bool {
        self.fitted_in(name).is_some()
    }

    /// The bytes of `name` that are the letters, as stretches in order. `fc` is bytes 0 to 1 and 6 to 7 of `fixed_clock`.
    /// None where it does not have them.
    pub fn marks_in(&self, name: &str) -> Vec<Range<usize>> {
        let Some(fitted) = self.fitted_in(name) else {
            return Vec::new();
        };
        let characters: Vec<Character> = self.characters_of(name).collect();
        let places = match fitted.fit {
            Fit::Whole | Fit::Start => (0..self.letters.len()).collect(),
            Fit::StartsOfWords => self.places_at_starts_of_words(&characters),
            Fit::OneStretch => self.places_in_one_stretch(&characters),
            Fit::Apart => self.places_apart(&characters),
        };
        joined(places.into_iter().map(|at| characters[at].bytes.clone()))
    }

    /// The bit that says that every letter is found. `None` for a word of no letter, and for one of too many.
    fn all_letters(&self) -> Option<u128> {
        let count = self.letters.len();
        (1..=MOST_LETTERS).contains(&count).then(|| 1 << count)
    }

    fn characters_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = Character> + 'a {
        let mut ahead = name.char_indices().peekable();
        let mut before = None;
        iter::from_fn(move || {
            let (at, character) = ahead.next()?;
            let after = ahead.peek().map(|(_, after)| *after);
            let starts_a_word = starts_a_word(before.replace(character), character, after);
            Some(Character {
                bytes: at..at + character.len_utf8(),
                found_for: self.letters_found_by(character),
                starts_a_word,
            })
        })
    }

    fn letters_found_by(&self, character: char) -> u128 {
        match self.for_ascii.get(character as usize) {
            Some(found_for) => *found_for,
            None => letters_found_by(&self.letters, character),
        }
    }

    /// Which characters are the letters as starts of words, worked out from the last letter back: a letter that is not
    /// the first of its word follows the one before it, and one that is may follow at any distance.
    fn places_at_starts_of_words(&self, characters: &[Character]) -> Vec<usize> {
        let mut found = Found::nothing_yet();
        let after_each: Vec<u128> = characters
            .iter()
            .map(|character| {
                found.go_on(character);
                found.in_this_word
            })
            .collect();
        let last_with = |count: usize, before: usize| {
            let has_them = |at: &usize| after_each[*at] & (1 << count) != 0;
            (0..before).rev().find(has_them)
        };
        let count = self.letters.len();
        let last = last_with(count, characters.len()).map(|at| (at, count));
        let mut places: Vec<usize> = iter::successors(last, |(at, count)| {
            let left = count - 1;
            let before = match characters[*at].starts_a_word {
                _ if left == 0 => None,
                true => last_with(left, *at),
                false => Some(at - 1),
            };
            before.map(|before| (before, left))
        })
        .map(|(at, _)| at)
        .collect();
        places.reverse();
        places
    }

    fn places_in_one_stretch(&self, characters: &[Character]) -> Vec<usize> {
        let is_it = |stretch: &[Character]| {
            let mut letters = (0..).zip(stretch);
            letters.all(|(letter, character): (u32, _)| character.found_for & (1 << letter) != 0)
        };
        let count = self.letters.len();
        let first = characters.windows(count).position(is_it).unwrap_or(0);
        (first..first + count).collect()
    }

    fn places_apart(&self, characters: &[Character]) -> Vec<usize> {
        let mut ahead = characters.iter().enumerate();
        let next_for = |letter: usize| {
            let is_it =
                |(_, character): &(usize, &Character)| character.found_for & (1 << letter) != 0;
            ahead.find(is_it).map(|(at, _)| at)
        };
        (0..self.letters.len()).filter_map(next_for).collect()
    }
}

/// How many of the letters are found so far, in each way: `n` is in a set when the first `n` are.
struct Found {
    /// The name so far is them.
    whole: u128,
    /// The name starts with them.
    start: u128,
    /// The word that is read ends with them so far, those of the words before it included.
    in_this_word: u128,
    /// They are starts of words.
    starts_of_words: u128,
    /// The name so far ends with them.
    this_stretch: u128,
    /// They are one stretch.
    one_stretch: u128,
    /// They are in order.
    apart: u128,
}

impl Found {
    fn nothing_yet() -> Found {
        const NONE_OF_THEM: u128 = 1;
        Found {
            whole: NONE_OF_THEM,
            start: 0,
            in_this_word: 0,
            starts_of_words: NONE_OF_THEM,
            this_stretch: 0,
            one_stretch: 0,
            apart: NONE_OF_THEM,
        }
    }

    /// Reads the next character of the name.
    fn go_on(&mut self, character: &Character) {
        let one_more = |found: u128| (found & character.found_for) << 1;
        self.whole = one_more(self.whole);
        self.start |= self.whole;
        self.in_this_word = one_more(if character.starts_a_word {
            self.starts_of_words
        } else {
            self.in_this_word
        });
        self.starts_of_words |= self.in_this_word;
        self.this_stretch = one_more(self.this_stretch | 1);
        self.one_stretch |= self.this_stretch;
        self.apart |= one_more(self.apart);
    }

    /// The best way in which `all` letters are found, once the name is read.
    fn fit_of(&self, all: u128) -> Option<Fit> {
        let ways = [
            (self.whole, Fit::Whole),
            (self.start, Fit::Start),
            (self.starts_of_words, Fit::StartsOfWords),
            (self.one_stretch, Fit::OneStretch),
            (self.apart, Fit::Apart),
        ];
        let best = ways.iter().find(|(found, _)| found & all != 0);
        best.map(|(_, fit)| *fit)
    }
}

/// `stretches`, in order and with none twice, with those that touch or overlap joined: bytes 0 to 1 and 1 to 2 are 0 to 2.
pub fn joined(stretches: impl Iterator<Item = Range<usize>>) -> Vec<Range<usize>> {
    let mut in_order: Vec<Range<usize>> = stretches.collect();
    in_order.sort_unstable_by_key(|stretch| stretch.start);
    let mut joined: Vec<Range<usize>> = Vec::new();
    for stretch in in_order {
        match joined.last_mut() {
            Some(last) if stretch.start <= last.end => last.end = last.end.max(stretch.end),
            _ => joined.push(stretch),
        }
    }
    joined
}

/// Which of `letters` `character` is found for, one bit each.
fn letters_found_by(letters: &[char], character: char) -> u128 {
    let small = character.to_lowercase().next();
    let is_found = |letter: &char| *letter == character || Some(*letter) == small;
    let counted = letters.iter().take(MOST_LETTERS).enumerate();
    counted
        .filter(|(_, letter)| is_found(letter))
        .fold(0, |found_for, (at, _)| found_for | 1 << at)
}

/// Whether a word of a name begins with `character`: `HTTPServer_v2` has the words `HTTP`, `Server` and `v2`.
fn starts_a_word(before: Option<char>, character: char, after: Option<char>) -> bool {
    if !character.is_alphanumeric() {
        return false;
    }
    match before {
        Some(before) if before.is_alphanumeric() => {
            let after_is_small = after.is_some_and(char::is_lowercase);
            character.is_uppercase() && (!before.is_uppercase() || after_is_small)
        }
        _ => true,
    }
}
