//! Narrowing a list by what is typed: which rows have the letters, and which of them is first.

use std::cmp::Reverse;

/// How well a row has the letters that are typed, the best last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    InOrderInAnyCase,
    InOrder,
    AsOneStretchInAnyCase,
    AsOneStretch,
}

/// What is typed, and the same in small letters.
struct Typed<'a> {
    as_it_is: &'a str,
    in_small_letters: String,
}

/// Which of `rows` have the characters of `typed` in order, by their index, the best first. With nothing
/// typed it is all of them, in their order.
///
/// A row that has them as one stretch comes before one that has them apart, and in each of these the same
/// case comes before any case. Of rows that are as good the shorter comes first, and then the order given
/// decides. With `clo` typed, `tests/clock.rs` comes before `src/platform/ports/clock.rs`, then comes
/// `docs/CLOSING.md`, and then `src/cli/lookup.rs`.
pub fn narrowed(typed: &str, rows: &[String]) -> Vec<usize> {
    if typed.is_empty() {
        return (0..rows.len()).collect();
    }
    let typed = Typed {
        as_it_is: typed,
        in_small_letters: small_letters(typed),
    };
    let mut fitting: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| Some((Reverse(typed.fit(row)?), row.chars().count(), index)))
        .collect();
    fitting.sort_unstable();
    fitting.into_iter().map(|(_, _, index)| index).collect()
}

impl Typed<'_> {
    /// How well `row` has the letters, or `None` when it does not have them all in order.
    fn fit(&self, row: &str) -> Option<Fit> {
        if row.contains(self.as_it_is) {
            return Some(Fit::AsOneStretch);
        }
        let small = small_letters(row);
        if small.contains(&self.in_small_letters) {
            Some(Fit::AsOneStretchInAnyCase)
        } else if has_in_order(row, self.as_it_is) {
            Some(Fit::InOrder)
        } else {
            has_in_order(&small, &self.in_small_letters).then_some(Fit::InOrderInAnyCase)
        }
    }
}

/// Letter by letter, so that a letter is the same small one wherever it stands in a word.
fn small_letters(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Whether `row` has every character of `typed`, each after the one before: `lookup` has `lkp`.
fn has_in_order(row: &str, typed: &str) -> bool {
    let mut left = row.chars();
    typed.chars().all(|wanted| left.any(|one| one == wanted))
}
