//! A hunk: a run of whole lines that agents put in a file and no person has reviewed.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::kernel::text::Text;

use super::agent::AgentSeen;
use super::line_edit::{LineEdit, Step, equal_ends, lines_of};

/// The number of a hunk: 1 for the first of its file, and never used for another there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HunkNumber(pub u64);

impl HunkNumber {
    /// Of the one hunk that a deleted file is shown as. No hunk in a file has it.
    pub const OF_A_DELETED_FILE: HunkNumber = HunkNumber(0);
}

/// The numbers that hunks still get.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HunkNumbers {
    next: HunkNumber,
}

impl Default for HunkNumbers {
    fn default() -> HunkNumbers {
        HunkNumbers {
            next: HunkNumber(1),
        }
    }
}

impl HunkNumbers {
    /// Those after the highest number in `hunks`.
    pub fn after(hunks: &[HeldHunk]) -> HunkNumbers {
        let last = hunks.iter().map(|hunk| hunk.number.0).max().unwrap_or(0);
        HunkNumbers {
            next: HunkNumber(last + 1),
        }
    }
    fn take(&mut self) -> HunkNumber {
        let number = self.next;
        self.next = HunkNumber(number.0 + 1);
        number
    }
}

/// A hunk with all its text, as whoever asks gets it. A line has its line end, so the last line of a file may be
/// told from one with a line end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub number: HunkNumber,
    /// The first of its new lines in the file, counted from 1. With no new lines it is the line that its old lines stood
    /// above, which is the line after the last where they were at the end.
    pub first_line: usize,
    /// The lines that stand there now and are not reviewed.
    pub new: Vec<String>,
    /// The reviewed lines that they stand for.
    pub old: Vec<String>,
    pub by: BTreeSet<AgentSeen>,
}

/// A hunk as it is held: its new lines are those of the live text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldHunk {
    pub number: HunkNumber,
    pub first_line: usize,
    /// How many new lines it has. With none it is a place between two lines.
    pub new_lines: usize,
    pub old: Arc<[String]>,
    pub by: BTreeSet<AgentSeen>,
}

impl HeldHunk {
    /// The hunk of the `count` lines from `first_line` on, which stand for no reviewed line.
    pub fn of_lines_put_in(
        first_line: usize,
        count: usize,
        by: BTreeSet<AgentSeen>,
        numbers: &mut HunkNumbers,
    ) -> HeldHunk {
        HeldHunk {
            number: numbers.take(),
            first_line,
            new_lines: count,
            old: Arc::from([]),
            by,
        }
    }

    /// The hunk with its text, where `text` is the live one.
    pub fn in_full(&self, text: &Text) -> Hunk {
        Hunk {
            number: self.number,
            first_line: self.first_line,
            new: lines_of(text, self.first_line, self.new_lines),
            old: self.old.to_vec(),
            by: self.by.clone(),
        }
    }

    /// The line after its last new one.
    pub fn end(&self) -> usize {
        self.first_line + self.new_lines
    }

    /// Whether its new lines are its old ones again. There is nothing to review then. The hunk waits all the same, as
    /// it was the disk that put them there and may take them away again, as `git checkout` does.
    pub fn waits(&self, text: &Text) -> bool {
        self.new_lines == self.old.len()
            && lines_of(text, self.first_line, self.new_lines)[..] == self.old[..]
    }

    /// Whether `edit` takes a new line of it, or puts lines strictly inside it. One with no new lines is touched when its
    /// place is strictly inside the lines that go.
    pub fn is_touched_by(&self, edit: &LineEdit) -> bool {
        !edit.does_nothing() && edit.first < self.end() && self.first_line < edit.end()
    }

    /// Whether `edit` touches it or a line next to it.
    pub fn borders(&self, edit: &LineEdit) -> bool {
        edit.first <= self.end() && self.first_line <= edit.end()
    }

    /// Whether this one has no new lines and `step` puts its old ones back there, as `git checkout` does. One with no old
    /// lines either waits for those of the agent that the disk took away, and takes any for them: which they were is not
    /// kept, and what is in doubt is to review.
    pub fn gets_its_lines_back_by(&self, step: &Step) -> bool {
        let edit = &step.lines;
        let is_at_its_place =
            self.new_lines == 0 && edit.taken == 0 && edit.first == self.first_line;
        let has_its_lines =
            || self.old.is_empty() || self.old[..] == lines_of(&step.after, edit.first, edit.put);
        is_at_its_place && has_its_lines()
    }

    /// Whether `edit` touches it, or it has no new lines and its place is where the lines that go begin or end.
    pub fn is_beside(&self, edit: &LineEdit) -> bool {
        self.is_touched_by(edit) || (self.new_lines == 0 && self.borders(edit))
    }

    /// Whether it is below `edit`, which does not touch it. One with no new lines stays above lines put at its place.
    pub fn is_below(&self, edit: &LineEdit) -> bool {
        let is_at_the_very_start = self.new_lines == 0 && self.first_line == edit.first;
        self.first_line >= edit.end() && !is_at_the_very_start
    }

    /// This one after `edit`, which does not touch it.
    pub fn moved_by(&self, edit: &LineEdit) -> HeldHunk {
        if self.is_below(edit) {
            self.at_line(edit.moved(self.first_line))
        } else {
            self.clone()
        }
    }

    pub fn at_line(&self, first_line: usize) -> HeldHunk {
        HeldHunk {
            first_line,
            ..self.clone()
        }
    }

    /// What is left of it once a person made `edit`: the new lines that the edit did not touch, which are two hunks when
    /// lines between them were touched. The old lines stay with the first of them. When no new line is left, nothing is:
    /// the person has put something else in the place of the old lines.
    pub fn after_typing(&self, edit: &LineEdit, numbers: &mut HunkNumbers) -> Vec<HeldHunk> {
        if !self.is_touched_by(edit) {
            return vec![self.moved_by(edit)];
        }
        let above = edit.first.saturating_sub(self.first_line);
        let below = self.end().saturating_sub(edit.end());
        let is_above = (above > 0).then(|| HeldHunk {
            new_lines: above,
            ..self.clone()
        });
        let is_below = (below > 0).then(|| HeldHunk {
            first_line: edit.end_after(),
            new_lines: below,
            ..self.clone()
        });
        match (is_above, is_below) {
            (Some(above), Some(below)) => {
                let without_the_old = HeldHunk {
                    number: numbers.take(),
                    old: Arc::from([]),
                    ..below
                };
                vec![above, without_the_old]
            }
            (above, below) => above.into_iter().chain(below).collect(),
        }
    }

    /// One hunk of `edit`, which was made to the text `before`, and of `joined`, the hunks that become part of it. It
    /// has the names in `by` and theirs.
    ///
    /// Its old lines are theirs, and the lines between them and of the edit, which were in no hunk.
    pub fn of_these(
        joined: &[HeldHunk],
        edit: &LineEdit,
        by: &BTreeSet<AgentSeen>,
        before: &Text,
        numbers: &mut HunkNumbers,
    ) -> HeldHunk {
        let first = joined
            .iter()
            .fold(edit.first, |first, hunk| first.min(hunk.first_line));
        let end = joined
            .iter()
            .fold(edit.end(), |end, hunk| end.max(hunk.end()));
        HeldHunk {
            number: joined
                .first()
                .map_or_else(|| numbers.take(), |hunk| hunk.number),
            first_line: first,
            new_lines: edit.moved(end) - first,
            old: reviewed_lines(joined, before, first, end).into(),
            by: joined
                .iter()
                .flat_map(|hunk| &hunk.by)
                .chain(by)
                .copied()
                .collect(),
        }
    }

    /// This one without the lines at its two ends that are the same in both texts, or `None` when that leaves nothing.
    /// `text` is the live one.
    pub fn without_equal_ends(self, text: &Text) -> Option<HeldHunk> {
        let new = lines_of(text, self.first_line, self.new_lines);
        let (above, below) = equal_ends(&self.old, &new);
        let old = &self.old[above..self.old.len() - below];
        let new_lines = self.new_lines - above - below;
        (new_lines > 0 || !old.is_empty()).then(|| HeldHunk {
            number: self.number,
            first_line: self.first_line + above,
            new_lines,
            old: old.into(),
            by: self.by,
        })
    }
}

/// The reviewed lines that the lines from `first` to before `end` of `text` stand for, where `hunks` are those in them.
fn reviewed_lines(hunks: &[HeldHunk], text: &Text, first: usize, end: usize) -> Vec<String> {
    let start = (first, Vec::new());
    let (below, mut reviewed) = hunks.iter().fold(start, |(line, mut reviewed), hunk| {
        reviewed.extend(lines_of(text, line, hunk.first_line - line));
        reviewed.extend(hunk.old.iter().cloned());
        (hunk.end(), reviewed)
    });
    reviewed.extend(lines_of(text, below, end - below));
    reviewed
}
