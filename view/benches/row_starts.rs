//! The benchmark of long lines: times how long the rows of a block take to work out, which each key does for its whole
//! block, and holds it to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide-view`. It prints one line per text and exits with status 1 when one is over
//! its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it, because shared runners are too noisy to judge).

#[path = "../../benches/support/harness.rs"]
mod harness;

use std::time::Duration;

use sorcerer_ide_view::selections::hidden_indent::HiddenIndent;
use sorcerer_ide_view::selections::row_starts::{Room, RowStarts};
use sorcerer_ide_view::selections::text::LineStarts;

/// The columns of the window that a person opens, with 118 cells for a row.
const COLUMNS: usize = 120;

const TIMED_RUNS: usize = 1000;
const ONE_MEGABYTE: usize = 1024 * 1024;

fn main() {
    let of_short_lines = include_str!("../tests/neovim/cases.toml").to_string();
    let words = one_line_of("a long line of words, with a (bracket) here and there; ");
    let tabs = one_line_of("a long line of words,\twith a (bracket)\there and there; ");
    let results = [
        measured("6,000 lines, few of them long", 500, &of_short_lines),
        measured("1 MB of words on one line", 2_000, &words),
        measured("1 MB of words and tabs on one line", 3_000, &tabs),
    ];
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}

/// `words` as often as a line of 1 MB has room for.
fn one_line_of(words: &str) -> String {
    words.repeat(ONE_MEGABYTE / words.len())
}

/// How long the rows of `text` take, against a budget of so many `microseconds`.
fn measured(name: &str, microseconds: u64, text: &str) -> harness::Result {
    let lines = LineStarts::of(text);
    let hidden = HiddenIndent::default();
    let room = Room::in_a_window(COLUMNS, "a.toml");
    let budget = Duration::from_micros(microseconds);
    harness::measure(
        name,
        budget,
        TIMED_RUNS,
        || (),
        |()| RowStarts::of(text, &lines, &hidden, room),
    )
}
