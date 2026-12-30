//! The lines that the disk moved out of hunks, as `cargo fmt` does when it sorts what an agent imports. An agent wrote them
//! and no person has read them, so they are to review where they are now.

use std::collections::{BTreeMap, BTreeSet};

use crate::kernel::text::Text;

use super::agent::AgentSeen;
use super::hunk::{HeldHunk, HunkNumbers};
use super::line_edit::{Step, lines_of};

/// The lines that went out of hunks, by their words, with the agents of the hunk of each. A formatter may indent a line
/// anew, so the white space at its two ends is no part of it. A blank line is none.
struct LinesGone(BTreeMap<String, Vec<BTreeSet<AgentSeen>>>);

/// A line that went out of a hunk of the agents `by` and stands at `line` now.
struct MovedLine {
    line: usize,
    by: BTreeSet<AgentSeen>,
}

/// The hunks `after`, which the disk left of the hunks `before` by `steps`, with one for each run of lines that it took out
/// of a hunk and put in elsewhere.
///
/// An agent puts `use z;` above `use a;`, and the formatter takes it out there and puts it in below `use p;`. That line is
/// a hunk of the agent's. A line put in that is in a hunk already needs none, and one that went from no hunk makes none.
pub fn with_the_moved_lines(
    before: &[HeldHunk],
    after: Vec<HeldHunk>,
    steps: &[Step],
    numbers: &mut HunkNumbers,
) -> Vec<HeldHunk> {
    let (Some(first), Some(last)) = (steps.first(), steps.last()) else {
        return after;
    };
    let gone = LinesGone::from(before, &first.before).but_for_those_in(&after, &last.after);
    let moved = gone.found_among(&lines_put_outside(&after, steps), &last.after);
    let runs = moved.chunk_by(MovedLine::goes_on_in);
    runs.fold(after, |hunks, run| with_a_hunk_of(run, hunks, numbers))
}

impl LinesGone {
    /// All lines of `hunks`, as if each had gone.
    fn from(hunks: &[HeldHunk], text: &Text) -> LinesGone {
        let mut gone = LinesGone(BTreeMap::new());
        for hunk in hunks {
            for line in new_lines(hunk, text) {
                gone.0.entry(line).or_default().push(hunk.by.clone());
            }
        }
        gone
    }

    /// These but for the lines that are in `hunks`. A line that is there twice is left out twice.
    fn but_for_those_in(mut self, hunks: &[HeldHunk], text: &Text) -> LinesGone {
        for line in hunks.iter().flat_map(|hunk| new_lines(hunk, text)) {
            self.take(&line);
        }
        self
    }

    /// Which of the lines `put` in `text` are these, each found once, down the file.
    fn found_among(mut self, put: &BTreeSet<usize>, text: &Text) -> Vec<MovedLine> {
        let moved = put.iter().filter_map(|line| {
            let by = self.take(&words_of_line(*line, text))?;
            Some(MovedLine { line: *line, by })
        });
        moved.collect()
    }

    fn take(&mut self, line: &str) -> Option<BTreeSet<AgentSeen>> {
        self.0.get_mut(line)?.pop()
    }
}

impl MovedLine {
    /// Whether `below` is the next line, by the same agents.
    fn goes_on_in(&self, below: &MovedLine) -> bool {
        below.line == self.line + 1 && below.by == self.by
    }
}

/// The new lines of `hunk`, each as its words. Blank ones are left out.
fn new_lines(hunk: &HeldHunk, text: &Text) -> impl Iterator<Item = String> {
    let lines = (hunk.first_line..hunk.end()).map(|line| words_of_line(line, text));
    lines.filter(|line| !line.is_empty())
}

fn words_of_line(line: usize, text: &Text) -> String {
    lines_of(text, line, 1).concat().trim().to_string()
}

/// The lines that `steps` put in, but for those in `hunks`. The steps of a diff go down the file, so none moves what one
/// before it has put in.
fn lines_put_outside(hunks: &[HeldHunk], steps: &[Step]) -> BTreeSet<usize> {
    let put = steps
        .iter()
        .flat_map(|step| step.lines.first..step.lines.end_after());
    let in_hunks: BTreeSet<usize> = hunks
        .iter()
        .flat_map(|hunk| hunk.first_line..hunk.end())
        .collect();
    put.filter(|line| !in_hunks.contains(line)).collect()
}

/// `hunks` with one of the lines of `run`, which stands for no reviewed line.
fn with_a_hunk_of(
    run: &[MovedLine],
    mut hunks: Vec<HeldHunk>,
    numbers: &mut HunkNumbers,
) -> Vec<HeldHunk> {
    let first = &run[0];
    let place = hunks.partition_point(|hunk| hunk.end() <= first.line);
    let one = HeldHunk::of_lines_put_in(first.line, run.len(), first.by.clone(), numbers);
    hunks.insert(place, one);
    hunks
}
