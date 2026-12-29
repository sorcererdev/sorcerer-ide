//! The kernel's text: edits give new texts, offsets are checked, and equal text is one version.

mod support;

use sorcerer_ide::kernel::hash::Hash;
use sorcerer_ide::kernel::text::{Text, TextError};
use support::MONEY_TEST;

const EURO_TEST: &str = "it(\"formats €4.20\", () => {});";

#[test]
fn the_example_file_is_233_bytes() {
    assert_eq!(Text::new(MONEY_TEST).len(), 233);
}

#[test]
fn an_edit_gives_a_new_text_and_leaves_the_old_one() {
    let a = Text::new(MONEY_TEST);

    let b = a.replace(209..209, "5").unwrap();

    assert_eq!(b.len(), 234);
    assert!(b.to_string().contains("roundMoney(4.25)"));
    assert_eq!(a.len(), 233);
    assert_eq!(a, Text::new(MONEY_TEST));
}

#[test]
fn byte_209_is_line_9_25_bytes_in() {
    let text = Text::new(MONEY_TEST);

    let place = text.line_column(209).unwrap();

    assert_eq!((place.line, place.column), (9, 25));
    assert_eq!(text.start_of_line(9), Some(184));
    assert_eq!(text.start_of_line(12), Some(233));
    assert_eq!(text.start_of_line(13), None);
}

#[test]
fn an_offset_inside_a_character_is_refused() {
    let text = Text::new(EURO_TEST);
    let inside = TextError::InsideACharacter { offset: 13 };

    assert_eq!(text.replace(13..13, "x").map(|_| ()), Err(inside));
    assert_eq!(
        text.slice(12..13),
        Err(TextError::InsideACharacter { offset: 13 })
    );
    assert_eq!(
        text.line_column(14).map(|_| ()),
        Err(TextError::InsideACharacter { offset: 14 })
    );
}

#[test]
fn a_whole_character_can_be_sliced_and_replaced() {
    let text = Text::new(EURO_TEST);

    assert_eq!(text.slice(12..15).unwrap(), "€");
    assert_eq!(
        text.replace(12..15, "$").unwrap().to_string(),
        "it(\"formats $4.20\", () => {});"
    );
}

#[test]
fn an_offset_past_the_end_is_refused() {
    let text = Text::new(MONEY_TEST);

    assert_eq!(
        text.replace(234..234, "x").map(|_| ()),
        Err(TextError::OutOfRange {
            offset: 234,
            len: 233
        })
    );
    let (start, end) = (5, 3);

    assert_eq!(
        text.replace(start..end, "").map(|_| ()),
        Err(TextError::Backwards { start: 5, end: 3 })
    );
}

#[test]
fn an_insert_at_the_very_end_is_allowed() {
    let text = Text::new(MONEY_TEST).replace(233..233, "// end\n").unwrap();

    assert_eq!(text.len(), 240);
    assert!(text.to_string().ends_with("});\n// end\n"));
}

#[test]
fn equal_text_is_the_same_version() {
    let a = Text::new(MONEY_TEST);
    let b = Text::new(MONEY_TEST);

    let edited = a.replace(209..209, "5").unwrap();
    let edited_back = edited.replace(209..210, "").unwrap();

    assert_eq!(a.version(), b.version());
    assert_ne!(a.version(), edited.version());
    assert_eq!(a.version(), edited_back.version());
}

#[test]
fn an_edited_text_has_the_right_version_whether_or_not_the_original_was_read_first() {
    let read_first = Text::new(MONEY_TEST);
    let version_before = read_first.version();
    let edited_after_reading = read_first.replace(209..209, "5").unwrap();

    let not_read = Text::new(MONEY_TEST);
    let edited_without_reading = not_read.replace(209..209, "5").unwrap();

    let expected = Text::new(&edited_after_reading.to_string()).version();
    assert_eq!(edited_after_reading.version(), expected);
    assert_eq!(edited_without_reading.version(), expected);
    assert_ne!(expected, version_before);
    assert_eq!(read_first.clone().version(), version_before);
}

#[test]
fn an_empty_text_works() {
    let text = Text::new("");

    let place = text.line_column(0).unwrap();

    assert_eq!(text.len(), 0);
    assert!(text.is_empty());
    assert_eq!((place.line, place.column), (1, 0));
    assert_eq!(text.start_of_line(1), Some(0));
    assert_eq!(text.replace(0..0, "a").unwrap().to_string(), "a");
}

#[test]
fn lines_end_at_a_line_feed_or_a_carriage_return_and_line_feed() {
    let text = Text::new("a\r\nbc\nd");

    let at_d = text.line_column(6).unwrap();

    assert_eq!((at_d.line, at_d.column), (3, 0));
    assert_eq!(text.start_of_line(2), Some(3));
    assert_eq!(text.start_of_line(4), None);
}

#[test]
fn a_hash_prints_as_32_hex_digits() {
    let printed = Hash::of(&[b"abc".as_slice()]).to_string();

    assert_eq!(printed.len(), 32);
    assert!(printed.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn a_hash_is_read_back_from_its_32_digits_alone() {
    let hash = Hash::of(&[b"abc".as_slice()]);
    let printed = hash.to_string();

    assert_eq!(Hash::from_digits(&printed), Some(hash));
    assert_eq!(Hash::from_digits(&printed[1..]), None);
    assert_eq!(Hash::from_digits(&format!("{printed}0")), None);
    assert_eq!(Hash::from_digits(&"x".repeat(32)), None);
    assert_eq!(Hash::from_digits(&"é".repeat(16)), None);
    assert_eq!(Hash::from_digits(&"+1".repeat(16)), None);
}

#[test]
fn the_parts_of_a_hash_are_length_prefixed() {
    let split_after_ab = Hash::of(&[b"ab".as_slice(), b"c"]);
    let split_after_a = Hash::of(&[b"a".as_slice(), b"bc"]);

    assert_ne!(split_after_ab, split_after_a);
}

#[test]
fn a_long_text_built_by_edits_has_the_version_of_the_same_string() {
    let line = "  expect(roundMoney(2.005)).toBe(2.01);\n";
    let built = (0..8_000).fold(Text::new(""), |text, _| {
        text.replace(text.len()..text.len(), line).unwrap()
    });
    let whole = line.repeat(8_000);

    assert_eq!(built.len(), 320_000);
    assert_eq!(built.version(), Text::new(&whole).version());
}
