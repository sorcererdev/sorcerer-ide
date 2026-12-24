use sorcerer_ide::kernel::{
    hash::Hash,
    hex_start::{HexStart, HexStartError},
    text::Text,
};

#[test]
fn an_8_digit_start_fits_its_hash() {
    let hash = Hash::of(&[b"x"]);
    let digits = hash.to_string();

    let start = HexStart::parse(&digits[..8]).unwrap();

    assert!(start.fits(&hash));
    assert!(!HexStart::parse(&digits[1..9]).unwrap().fits(&hash));
}

#[test]
fn all_32_digits_fit() {
    let hash = Hash::of(&[b"x"]);

    assert!(HexStart::parse(&hash.to_string()).unwrap().fits(&hash));
}

#[test]
fn upper_case_is_accepted_and_kept_lower() {
    let start = HexStart::parse("5613ED5A").unwrap();

    assert_eq!(start.as_str(), "5613ed5a");
}

#[test]
fn seven_digits_are_too_short() {
    assert_eq!(
        HexStart::parse("5613ed5"),
        Err(HexStartError::TooShort { digits: 7 })
    );
}

#[test]
fn thirty_three_are_too_long() {
    assert_eq!(
        HexStart::parse(&"a".repeat(33)),
        Err(HexStartError::TooLong { digits: 33 })
    );
}

#[test]
fn a_g_is_not_hex() {
    assert_eq!(
        HexStart::parse("5613ed5g"),
        Err(HexStartError::NotHex { at: 7 })
    );
}

#[test]
fn a_version_gives_its_hash() {
    let version = Text::new("a").version();

    assert_eq!(version.hash().to_string(), version.to_string());
}
