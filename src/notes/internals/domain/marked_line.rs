//! The lines of the notes that are for an agent, and what is written into them.

use std::ops::Range;

use crate::kernel::note_line::{BELONGS, NoteMark, belongs_to_the_line_above};

/// The most of the notes above a line that its agent is told, in bytes.
const MOST_TOLD: usize = 8 * 1024;

/// What a line begins with that says why the task of the line above failed.
const FAILED: &str = "  failed: ";

/// A marked line, and those below it that belong to it. The bytes are those of the whole notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedLine {
    /// Counted from 1.
    pub number: usize,
    pub mark: NoteMark,
    /// Where the mark is.
    pub mark_at: Range<usize>,
    /// The text behind the mark, and the lines that belong to it, without those that say why it failed before.
    pub text: String,
    /// The end of the last line that belongs to it, before its line end: what is written about it goes here.
    pub end: usize,
}

/// The marked lines of `notes`, from the first to the last.
///
/// ```text
/// the clock is read twice
/// - [ ] read it once
///   and in the tests
/// - [?x3] who reads it?
/// ```
///
/// has two: line 2, whose text is `read it once` and `  and in the tests`, and line 4.
pub fn marked_lines(notes: &str) -> Vec<MarkedLine> {
    let lines = lines_with_their_place(notes);
    let marked = lines.iter().enumerate().filter_map(|(index, (at, line))| {
        let (mark, first) = NoteMark::read(line)?;
        let below: Vec<_> = lines[index + 1..]
            .iter()
            .take_while(|(_, line)| belongs_to_the_line_above(line))
            .collect();
        let (last_at, last) = below.last().copied().unwrap_or(&lines[index]);
        Some(MarkedLine {
            number: index + 1,
            mark,
            mark_at: *at..*at + mark.text().len(),
            text: text_of(first, below.iter().map(|(_, line)| *line)),
            end: last_at + last.len(),
        })
    });
    marked.collect()
}

/// Each line without its line end, with the byte that it begins at.
fn lines_with_their_place(notes: &str) -> Vec<(usize, &str)> {
    let begins = |at: &mut usize, line: &str| {
        let begins = *at;
        *at += line.len() + 1;
        Some(begins)
    };
    let places = notes.split('\n').scan(0, begins);
    places.zip(notes.split('\n')).collect()
}

fn text_of<'a>(first: &'a str, below: impl Iterator<Item = &'a str>) -> String {
    let asked = below.filter(|line| !line.starts_with(FAILED));
    let all: Vec<&str> = std::iter::once(first).chain(asked).collect();
    all.join("\n")
}

/// The notes above byte `at`, from the beginning of a line: the last 8 KiB of them at most.
pub fn notes_above(notes: &str, at: usize) -> &str {
    let above = &notes[..at];
    if above.len() <= MOST_TOLD {
        return above;
    }
    // A cut inside a character is moved to the next line, as any other is.
    let cut = above.len() - MOST_TOLD;
    let line_end = above.as_bytes()[cut..]
        .iter()
        .position(|byte| *byte == b'\n');
    line_end.map_or("", |end| &above[cut + end + 1..])
}

/// What an agent said last, as it is written at the end of a line. Two lines `It is.` and `Twice.` are
/// `\n  It is.\n  Twice.`, and words that are all blanks are nothing.
pub fn answer_below(words: &str) -> String {
    let shown = |line: &str| format!("\n{BELONGS}{}", without_control(line));
    words.trim().lines().map(shown).collect()
}

/// Why a task failed, as it is written at the end of a line.
pub fn failure_below(why: &str) -> String {
    format!("\n{FAILED}{why}")
}

/// The line for what was asked for at `place` in the code, and below it those that belong to it. The instruction
/// `read it once\nand test it` is `- [~3] read it once  @ src/a.rs:35` and `  and test it`. Whatever a line of the
/// instruction begins with, it is none of its own here. With no place the line ends with the text.
pub fn line_given_at_the_code(mark: NoteMark, instruction: &str, place: Option<&str>) -> String {
    let mut lines = instruction
        .lines()
        .map(without_control)
        .skip_while(|line| line.trim().is_empty());
    let first = lines.next().unwrap_or_default();
    let below: String = lines.map(|line| format!("\n{BELONGS}{line}")).collect();
    let place = place.map_or_else(String::new, |place| format!("  {place}"));
    format!("{}{}{place}{below}", mark.text(), first.trim())
}

/// `line` with no control character but the tab, and no blanks at its end.
fn without_control(line: &str) -> String {
    let letters = line
        .chars()
        .filter(|letter| *letter == '\t' || !letter.is_control());
    letters.collect::<String>().trim_end().to_string()
}
