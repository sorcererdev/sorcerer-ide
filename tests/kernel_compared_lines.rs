//! Two texts beside each other, line by line.

use proptest::prelude::*;
use sorcerer_ide::kernel::compared_lines::{LineIs, compared_lines};

/// Each line with its sign, such as `+two`.
fn signed(old: &str, new: &str) -> Vec<String> {
    let lines = compared_lines(old, new).into_iter();
    lines
        .map(|line| match line.is {
            LineIs::InBoth => format!(" {}", line.text),
            LineIs::New => format!("+{}", line.text),
            LineIs::Gone => format!("-{}", line.text),
        })
        .collect()
}

#[test]
fn a_line_that_changed_stands_below_the_one_that_it_was() {
    let lines = signed("one\ntwo\nthree\n", "one\n2\nthree\n");
    assert_eq!(lines, [" one", "-two", "+2", " three"]);
}

#[test]
fn a_text_from_nothing_is_all_new_and_one_that_went_is_all_gone() {
    assert_eq!(signed("", "one\n\n"), ["+one", "+"]);
    assert_eq!(signed("one", ""), ["-one"]);
}

#[test]
fn line_ends_are_no_change() {
    assert_eq!(signed("one\r\ntwo\r\n", "one\ntwo"), [" one", " two"]);
}

proptest! {
    #[test]
    fn both_texts_are_in_the_lines(old in "[ab\n]{0,30}", new in "[ab\n]{0,30}") {
        let lines = compared_lines(&old, &new);
        let without = |left_out: LineIs| -> Vec<&str> {
            let kept = lines.iter().filter(|line| line.is != left_out);
            kept.map(|line| line.text).collect()
        };
        prop_assert_eq!(without(LineIs::New), old.lines().collect::<Vec<_>>());
        prop_assert_eq!(without(LineIs::Gone), new.lines().collect::<Vec<_>>());
    }
}
