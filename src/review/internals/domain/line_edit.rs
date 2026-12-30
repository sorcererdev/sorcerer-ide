//! The whole lines of a text, and what an edit does to them.
//!
//! A line has its line end, so the lines of a text put one after another are the text, byte for byte. Only the last
//! line of a text may be without one. `a\nb` has the lines `a\n` and `b`, and the empty text has none.

use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::kernel::text::Text;

/// One edit as a change of whole lines: from the line `first`, counted from 1, `taken` lines go and `put` lines come in
/// their place.
///
/// A line that is the same before and after is not in it. So a letter typed in line 36 is `36, 1, 1`; a new line put
/// above it is `36, 0, 1`, whether it was put at the start of line 36 or at the end of line 35; and `dd` there is
/// `36, 1, 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineEdit {
    pub first: usize,
    pub taken: usize,
    pub put: usize,
}

impl LineEdit {
    /// What `put` in place of the bytes `replaced` of `before` does to its lines. `after` is what comes of it.
    fn of(replaced: &Range<usize>, put: &str, before: &Text, after: &Text) -> LineEdit {
        let put_up_to = replaced.start + put.len();
        let first = line_at(before, replaced.start);
        let line_below_is_whole =
            is_start_of_a_line(before, replaced.end) && is_start_of_a_line(after, put_up_to);
        let end = if line_below_is_whole {
            replaced.end
        } else {
            end_of_the_line_at(before, replaced.end)
        };
        let bytes_below = before.len() - end;
        let taken = lines_begun_before(before, end) + 1 - first;
        let put = lines_begun_before(after, after.len() - bytes_below) + 1 - first;
        LineEdit { first, taken, put }.without_equal_ends(
            &lines_of(before, first, taken),
            &lines_of(after, first, put),
        )
    }

    /// The line after the last that goes.
    pub fn end(&self) -> usize {
        self.first + self.taken
    }

    /// The line after the last that comes.
    pub fn end_after(&self) -> usize {
        self.first + self.put
    }

    pub fn does_nothing(&self) -> bool {
        self.taken == 0 && self.put == 0
    }

    /// Where a line below the edit is after it.
    pub fn moved(&self, line: usize) -> usize {
        line + self.put - self.taken
    }

    /// The edit that takes this one back, where the text above it has `first` as this one's first line.
    pub fn back_at(&self, first: usize) -> LineEdit {
        LineEdit {
            first,
            taken: self.put,
            put: self.taken,
        }
    }

    /// The same without the lines at its two ends that it leaves as they were, where `old` are its lines before and `new`
    /// those after. Those above are left out first.
    fn without_equal_ends(self, old: &[String], new: &[String]) -> LineEdit {
        let (above, below) = equal_ends(old, new);
        LineEdit {
            first: self.first + above,
            taken: self.taken - above - below,
            put: self.put - above - below,
        }
    }
}

/// One step of a change: an edit as a change of lines, and the texts around it.
#[derive(Clone, Debug)]
pub struct Step {
    pub lines: LineEdit,
    /// The line of the first byte that it replaces. No line above it is changed.
    pub begins_in: usize,
    pub before: Text,
    pub after: Text,
}

impl Step {
    /// The lines in which something was typed. The last line of a file may have no line end, and gets one when a line is
    /// opened below it, or loses it when that line goes. Nobody typed in it then, so it is not among them.
    pub fn lines_typed_in(&self) -> LineEdit {
        let LineEdit { first, taken, put } = self.lines;
        let old = without_line_ends(lines_of(&self.before, first, taken));
        let new = without_line_ends(lines_of(&self.after, first, put));
        self.lines.without_equal_ends(&old, &new)
    }
    /// This as one step for each run of the lines it puts in that `is_so` says the same of, down the file, with what it
    /// says. The first takes out all that goes. One that puts in no line is one step, of which it is not so.
    ///
    /// Of a step that puts in `mine`, `x` and `y`, where it is so of `mine` alone, the first puts in `mine` and the second
    /// `x` and `y` below it.
    pub fn in_runs(&self, is_so: impl Fn(&String) -> bool) -> Vec<(Step, bool)> {
        let LineEdit { first, taken, put } = self.lines;
        let new = lines_of(&self.after, first, put);
        if new.is_empty() {
            return vec![(self.clone(), false)];
        }
        let runs: Vec<&[String]> = new
            .chunk_by(|above, below| is_so(above) == is_so(below))
            .collect();
        let goes = bytes_of_lines(&self.before, first, taken);
        let steps = one_after_another(&self.before, &down_from(goes, &runs));
        let is_so_of_each = runs.iter().map(|run| is_so(&run[0]));
        steps.into_iter().zip(is_so_of_each).collect()
    }
}

/// The steps of `edits`, one after another, the first of which was made to `text`.
///
/// An undo brings a line back by two edits: one takes out what stands there, and the next puts the old text at that
/// very place. Those two are one step. Taken one by one, the first would leave nothing by which the lines above the
/// place could be told from those below it.
pub fn steps_of(text: &Text, edits: &[Edit]) -> Vec<Step> {
    one_after_another(text, &replacements(edits))
}

/// A step for each of `replacements`, the bytes that go and what comes there, the first of which is made to `text`.
fn one_after_another(text: &Text, replacements: &[(Range<usize>, String)]) -> Vec<Step> {
    let start = (text.clone(), Vec::new());
    let (_, steps) = replacements
        .iter()
        .fold(start, |(before, mut steps), (replaced, put)| {
            let after = text_after(&before, replaced, put);
            steps.push(Step {
                lines: LineEdit::of(replaced, put, &before, &after),
                begins_in: line_at(&before, replaced.start),
                before,
                after: after.clone(),
            });
            (after, steps)
        });
    steps
}

/// The bytes that each edit replaces, and what it puts there. An edit that puts text right after the text of the one
/// before it is united with that one.
fn replacements(edits: &[Edit]) -> Vec<(Range<usize>, String)> {
    let start: Vec<(Range<usize>, String)> = Vec::new();
    edits.iter().fold(start, |mut united, edit| {
        let replaced = edit.replaced();
        match united.last_mut() {
            Some((before, put))
                if replaced == (before.start + put.len()..before.start + put.len()) =>
            {
                put.push_str(edit.inserted());
            }
            _ => united.push((replaced, edit.inserted().to_string())),
        }
        united
    })
}

/// What puts each of `runs` in below the one before it, where the first goes in place of the bytes `goes`.
fn down_from(goes: Range<usize>, runs: &[&[String]]) -> Vec<(Range<usize>, String)> {
    let start = (goes, Vec::new());
    let (_, replacements) = runs
        .iter()
        .fold(start, |(replaced, mut replacements), run| {
            let put = run.concat();
            let below = replaced.start + put.len();
            replacements.push((replaced, put));
            (below..below, replacements)
        });
    replacements
}

/// How many lines at the start of both are the same, and how many at the end, no line counted twice.
///
/// Of `a, b, c` and `a, c` it is one and one; of `a, a` and `a` it is one and none.
pub fn equal_ends(old: &[String], new: &[String]) -> (usize, usize) {
    let is_equal = |(old, new): &(&String, &String)| old == new;
    let above = old.iter().zip(new).take_while(is_equal).count();
    let (old, new) = (&old[above..], &new[above..]);
    let from_the_end = old.iter().rev().zip(new.iter().rev());
    (above, from_the_end.take_while(is_equal).count())
}

/// The `count` lines of `text` from `first` on, or as many of them as there are.
pub fn lines_of(text: &Text, first: usize, count: usize) -> Vec<String> {
    let lines = first..first + count;
    lines
        .map(|line| text_of_lines(text, line, 1))
        .take_while(|line| !line.is_empty())
        .collect()
}

fn without_line_ends(lines: Vec<String>) -> Vec<String> {
    let lines = lines.iter();
    lines
        .map(|line| line.trim_end_matches(['\r', '\n']).to_string())
        .collect()
}

/// `text` with `put` in place of the bytes `replaced`.
fn text_after(text: &Text, replaced: &Range<usize>, put: &str) -> Text {
    let made = text.replace(replaced.clone(), put);
    made.expect("an edit of a change fits the text before it")
}

/// The text of the `count` lines of `text` from `first` on, or of as many as there are.
pub fn text_of_lines(text: &Text, first: usize, count: usize) -> String {
    let bytes = bytes_of_lines(text, first, count);
    text.slice(bytes).expect("lines begin between characters")
}

/// The bytes of the `count` lines of `text` from `first` on. No lines are the empty range where `first` begins, which is
/// the end of the text for the line after the last.
pub fn bytes_of_lines(text: &Text, first: usize, count: usize) -> Range<usize> {
    let start = |line| text.start_of_line(line).unwrap_or(text.len());
    start(first)..start(first + count)
}

/// How many lines `text` has.
pub fn count_of_lines(text: &Text) -> usize {
    lines_begun_before(text, text.len())
}

/// The line that the byte `at` is in, counted from 1. At the end of a text that ends with a line end it is the line
/// after the last.
pub fn line_at(text: &Text, at: usize) -> usize {
    let place = text.line_column(at).expect("an edit is in its text");
    place.line
}

fn is_start_of_a_line(text: &Text, at: usize) -> bool {
    text.line_column(at).is_ok_and(|place| place.column == 0)
}

fn end_of_the_line_at(text: &Text, at: usize) -> usize {
    bytes_of_lines(text, line_at(text, at), 1).end
}

fn lines_begun_before(text: &Text, at: usize) -> usize {
    if is_start_of_a_line(text, at) {
        line_at(text, at) - 1
    } else {
        line_at(text, at)
    }
}
