//! What matches a text that is looked for, in the open document and over the whole repository.

use std::ops::Range;

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::kernel::sought::Sought;

/// The bytes of `line` that match `sought`.
fn found_in(sought: &str, line: &str) -> Vec<Range<usize>> {
    Sought::of(sought).unwrap().stretches_in(line).collect()
}

#[test]
fn small_letters_find_any_case_and_a_capital_only_itself() {
    assert_eq!(found_in("time", "Time"), [Range { start: 0, end: 4 }]);
    assert!(found_in("Time", "time").is_empty());
    assert_eq!(found_in("ab", "ab AB Ab"), [0..2, 3..5, 6..8]);
    assert_eq!(found_in("Ab", "ab AB Ab"), [Range { start: 6, end: 8 }]);
}

#[test]
fn no_two_matches_share_a_letter() {
    assert_eq!(found_in("aa", "aaaa"), [0..2, 2..4]);
    assert_eq!(found_in("aa", "aaa"), [Range { start: 0, end: 2 }]);
}

#[test]
fn what_is_looked_for_is_plain_text() {
    assert_eq!(found_in(".*", "a.b .*"), [Range { start: 4, end: 6 }]);
}

#[test]
fn blanks_are_part_of_the_text() {
    assert!(found_in("a b", "ab").is_empty());
    assert!(found_in("a b", "a  b").is_empty());
    assert_eq!(found_in(" b", "a b"), [Range { start: 1, end: 3 }]);
}

/// `İ` has two bytes and its small form three, so a match goes by the letters of the line and not by those of the
/// line in small letters.
#[test]
fn a_letter_whose_small_form_is_longer_does_not_shift_a_match() {
    assert_eq!(found_in("x", "İİx"), [Range { start: 4, end: 5 }]);
    assert_eq!(found_in("é", "aÉ"), [Range { start: 1, end: 3 }]);
}

#[test]
fn an_empty_text_is_nothing_to_look_for() {
    assert_eq!(Sought::of(""), None);
}

#[test]
fn the_kelvin_sign_is_a_k() {
    assert_eq!(found_in("k", "\u{212a}"), [Range { start: 0, end: 3 }]);
}

/// Goes through every character there is, so that no other one than the Kelvin sign is forgotten.
#[test]
fn a_letter_finds_every_character_whose_small_form_it_is() {
    for character in '\u{80}'..=char::MAX {
        let small: String = character.to_lowercase().collect();
        if small.is_ascii() {
            let whole = 0..character.len_utf8();
            assert_eq!(found_in(&small, &character.to_string()), [whole]);
        }
    }
}

// --- The fast match and the plain one ---

/// The pieces the random texts are made of: letters in both cases, characters whose small form has another length
/// or is an ASCII letter, a sign that begins with the same byte as the Kelvin sign, and line ends.
const PIECES: [&str; 16] = [
    "a", "A", "k", "K", "i", "x", " ", ".", "\n", "\r\n", "İ", "\u{212a}", "é", "É", "ß", "…",
];

fn a_text(longest: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(select(&PIECES[..]), 0..=longest).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(Config { failure_persistence: None, rng_seed: RngSeed::Fixed(20_261_230), cases: 2_000, ..Config::default() })]

    #[test]
    fn it_finds_what_a_letter_by_letter_match_finds(sought in a_text(3), text in a_text(40)) {
        prop_assume!(!sought.is_empty());
        prop_assert_eq!(found_in(&sought, &text), found_letter_by_letter(&sought, &text));
    }
}

/// Tries each character of `text` as the start of a match, with nothing left out to be fast.
fn found_letter_by_letter(sought: &str, text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (start, _) in text.char_indices() {
        let is_free = found.last().is_none_or(|last| last.end <= start);
        if let Some(length) = length_of_a_match(sought, &text[start..])
            && is_free
        {
            found.push(start..start + length);
        }
    }
    found
}

fn length_of_a_match(sought: &str, text: &str) -> Option<usize> {
    let any_case = !sought.contains(char::is_uppercase);
    let as_compared = |character: char| -> String {
        if any_case {
            character.to_lowercase().collect()
        } else {
            character.to_string()
        }
    };
    let begins: Vec<char> = text.chars().take(sought.chars().count()).collect();
    let is_there = begins.len() == sought.chars().count()
        && begins
            .iter()
            .zip(sought.chars())
            .all(|(one, other)| as_compared(*one) == as_compared(other));
    is_there.then(|| begins.iter().map(|character| character.len_utf8()).sum())
}
