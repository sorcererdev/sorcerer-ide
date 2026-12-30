//! How hunks are rejected: which edits put their old lines back, and where the other hunks are then.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::kernel::text::Text;

use super::hunk::{HeldHunk, HunkNumber};
use super::line_edit::{bytes_of_lines, text_of_lines};

/// The edits of `text`, the live one, that put the old lines of `hunks` in place of their new ones, down the file.
///
/// Two hunks that touch are one edit, as two edits at one byte have no order. The two lines of the hunk 36-37 of version
/// A give one edit, with `        self.time` for them.
pub fn edits_that_turn_back(hunks: &[&HeldHunk], text: &Text) -> Vec<(Range<usize>, String)> {
    let runs = hunks.chunk_by(|above, below| above.end() == below.first_line);
    runs.map(|run| edit_that_turns_back(run, text)).collect()
}

/// The hunks that are left of `hunks` once those `chosen` are turned back, where they are then.
pub fn hunks_left(hunks: &[HeldHunk], chosen: &BTreeSet<HunkNumber>) -> Vec<HeldHunk> {
    let (mut put, mut taken) = (0, 0);
    let mut left = Vec::new();
    for hunk in hunks {
        if chosen.contains(&hunk.number) {
            put += hunk.old.len();
            taken += hunk.new_lines;
        } else {
            left.push(hunk.at_line(hunk.first_line + put - taken));
        }
    }
    left
}

/// One edit for the hunks of `run`, each of which begins where the one before it ends.
fn edit_that_turns_back(run: &[&HeldHunk], text: &Text) -> (Range<usize>, String) {
    let first = run[0].first_line;
    let count = run.iter().map(|hunk| hunk.new_lines).sum();
    let bytes = bytes_of_lines(text, first, count);
    let old = || run.iter().flat_map(|hunk| hunk.old.iter());
    let line_end = line_end_of(text, old());
    let lines = old().fold(String::new(), |above, line| {
        with_a_line_end_if_any(above, line_end) + line
    });
    let put = on_lines_of_its_own(lines, &bytes, text, line_end);
    (bytes, put)
}

/// `lines` as they are to be put in place of `bytes`, so that no line of them is joined to one beside them.
///
/// The last line of a file may have no line end. When such a line comes back and something is below it by now, it needs
/// one, which is `line_end`, and so does the line above when that has none.
fn on_lines_of_its_own(lines: String, bytes: &Range<usize>, text: &Text, line_end: &str) -> String {
    if lines.is_empty() {
        return lines;
    }
    let above = text.slice(0..bytes.start);
    let is_in_a_line = above.is_ok_and(|above| !above.is_empty() && !above.ends_with('\n'));
    let lines = if bytes.end < text.len() {
        with_a_line_end_if_any(lines, line_end)
    } else {
        lines
    };
    if is_in_a_line {
        format!("{line_end}{lines}")
    } else {
        lines
    }
}

/// `lines` with a line end after the last, if there is one and it has none.
fn with_a_line_end_if_any(mut lines: String, line_end: &str) -> String {
    if !lines.is_empty() && !lines.ends_with('\n') {
        lines.push_str(line_end);
    }
    lines
}

/// The line end that the first line of `text` has, or that of the first of `old` where it has none: `\r\n` in a file of
/// Windows, and else `\n`.
fn line_end_of<'a>(text: &Text, old: impl Iterator<Item = &'a String>) -> &'static str {
    let lines = [text_of_lines(text, 1, 1)].into_iter().chain(old.cloned());
    let with_an_end = lines.into_iter().find(|line| line.ends_with('\n'));
    if with_an_end.is_some_and(|line| line.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    }
}
