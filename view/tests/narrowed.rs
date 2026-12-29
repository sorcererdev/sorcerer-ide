//! Narrowing the rows of a list by what is typed: which rows stay, and which is first.

use sorcerer_ide_view::narrowed::narrowed;

fn rows(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| text.to_string()).collect()
}

/// The texts of `given` that `typed` leaves, the best first.
fn left_by<'a>(typed: &str, given: &[&'a str]) -> Vec<&'a str> {
    let left = narrowed(typed, &rows(given));
    left.into_iter().map(|index| given[index]).collect()
}

#[test]
fn a_stretch_comes_before_letters_apart_and_the_same_case_before_any() {
    let paths = [
        "src/platform/ports/clock.rs",
        "src/platform/adapters/fixed_clock.rs",
        "tests/clock.rs",
        "docs/CLOSING.md",
        "src/cli/lookup.rs",
    ];

    assert_eq!(
        left_by("clo", &paths),
        [
            "tests/clock.rs",
            "src/platform/ports/clock.rs",
            "src/platform/adapters/fixed_clock.rs",
            "docs/CLOSING.md",
            "src/cli/lookup.rs",
        ]
    );
}

/// The third rank is before the fourth, though its row is longer.
#[test]
fn letters_apart_in_the_same_case_come_before_those_in_any() {
    assert_eq!(left_by("ab", &["A_b", "a_long_b"]), ["a_long_b", "A_b"]);
}

#[test]
fn rows_of_one_rank_and_length_keep_their_order() {
    assert_eq!(
        left_by("x", &["bx", "xxx", "ax", "x"]),
        ["x", "bx", "ax", "xxx"]
    );
}

#[test]
fn a_row_without_the_letters_in_order_is_left_out() {
    assert_eq!(left_by("ab", &["ba", "a", "", "a-b"]), ["a-b"]);
    assert_eq!(left_by("aa", &["a", "xay"]), [""; 0]);
}

#[test]
fn with_nothing_typed_every_row_is_there_in_its_order() {
    assert_eq!(narrowed("", &rows(&["long", "a", "", "bc"])), [0, 1, 2, 3]);
}

#[test]
fn a_letter_that_is_not_ascii_is_found_in_either_case() {
    let texts = ["docs/ÉTOILE.md", "docs/étoile.md", "docs/etoile.md"];

    assert_eq!(left_by("ét", &texts), ["docs/étoile.md", "docs/ÉTOILE.md"]);
    assert_eq!(left_by("ée", &texts), ["docs/étoile.md", "docs/ÉTOILE.md"]);
}

/// As many files as a large repository has, narrowed in one call.
#[test]
fn twenty_thousand_paths_are_narrowed() {
    let paths: Vec<String> = (0..20_000)
        .map(|number| format!("src/folder_{}/file_{number}.rs", number % 100))
        .collect();

    let left = narrowed("file_19999", &paths);
    assert_eq!(left, [19_999]);
    assert_eq!(narrowed("rs", &paths).len(), 20_000);
}
