//! What one change of a person did to the hunks of a file, kept so that an undo of it puts them back.

use std::collections::BTreeSet;

use crate::kernel::text::Text;
use crate::workspace::ChangeMade;

use super::agent::AgentSeen;
use super::hunk::HeldHunk;
use super::line_edit::{LineEdit, Step, count_of_lines, steps_of, text_of_lines};

/// What a change did to the hunks: those it changed, as they were before it and as it left them.
///
/// A person types in line 37 of the hunk 36-37. It had that hunk, and left the hunk 36. The undo of it has the hunk 36
/// and leaves 36-37, so a redo is the same thing once more.
#[derive(Clone, Debug)]
pub struct Taken {
    /// The line of the first byte that the change replaced. No line above it was changed, so an undo of the change begins
    /// in the same line, moved by what others did above it since.
    began_in: usize,
    /// The lines that the change and those hunks were in, before it and after it.
    place: LineEdit,
    before: Text,
    after: Text,
    had: Vec<HeldHunk>,
    left: Vec<HeldHunk>,
    /// Whether it reviewed nothing. It is kept all the same when an undo alone could not tell where a hunk with no new
    /// lines was: above the lines that it brings back, or below them.
    only_moved_them: bool,
}

impl Taken {
    /// What `change` did, where the file had the hunks `before` and has those of `after` now, or `None` when it did
    /// no more than move them.
    pub fn by(change: &ChangeMade, before: &[HeldHunk], after: &[HeldHunk]) -> Option<Taken> {
        let steps = steps_of(&change.before, &change.edits);
        let place = lines_of_the_change(change, &steps);
        let (had, left) = those_changed(before, after, &place);
        (!had.is_empty() || !left.is_empty()).then(|| Taken {
            began_in: first_line_reached(&steps),
            place: with_the_hunks(&place, &had, &left),
            before: change.before.clone(),
            after: change.text.clone(),
            only_moved_them: had
                .iter()
                .map(|hunk| hunk.moved_by(&place))
                .eq(left.clone()),
            had,
            left,
        })
    }

    /// The hunks of the file after `change`, which takes this one back, where they were `now` before it: as they were
    /// before this one in its place, and everywhere else as they are.
    ///
    /// `None` when something else has changed the place since, or a hunk in it. An undo of all of that brings it back.
    pub fn put_back(&self, now: &[HeldHunk], change: &ChangeMade) -> Option<Vec<HeldHunk>> {
        let began_in = first_line_reached(&steps_of(&change.before, &change.edits));
        let here = |line: usize| {
            let moved = (line + began_in).checked_sub(self.began_in);
            moved.filter(|line| *line > 0)
        };
        let place = self.place.back_at(here(self.place.first)?);
        if !self.is_taken_back_whole_by(change, &place) {
            return None;
        }
        let moved = |hunks: &[HeldHunk]| -> Option<Vec<HeldHunk>> {
            let hunks = hunks.iter();
            hunks
                .map(|hunk| Some(hunk.at_line(here(hunk.first_line)?)))
                .collect()
        };
        let (left, had) = (moved(&self.left)?, moved(&self.had)?);
        let are_all_there = left.iter().all(|hunk| now.contains(hunk));
        let others: Vec<&HeldHunk> = now.iter().filter(|hunk| !left.contains(hunk)).collect();
        let is_alone = !others.iter().any(|hunk| hunk.is_touched_by(&place));
        (are_all_there && is_alone).then(|| {
            // By their side of the place and not by their line: two hunks with no new lines may be at one line.
            let (below, above): (Vec<&HeldHunk>, Vec<&HeldHunk>) =
                others.into_iter().partition(|hunk| hunk.is_below(&place));
            let below = below.into_iter().map(|hunk| hunk.moved_by(&place));
            above.into_iter().cloned().chain(had).chain(below).collect()
        })
    }

    /// Whether `change` found in its `place` the text that this one left there, and left the text that this one found.
    fn is_taken_back_whole_by(&self, change: &ChangeMade, place: &LineEdit) -> bool {
        let (found, left) = (&self.before, &self.after);
        let LineEdit { first, taken, put } = self.place;
        text_of_lines(&change.before, place.first, place.taken) == text_of_lines(left, first, put)
            && text_of_lines(&change.text, place.first, place.put)
                == text_of_lines(found, first, taken)
    }

    /// The agents of the hunks of which it reviewed something, or none when it only moved them.
    pub fn agents(&self) -> BTreeSet<AgentSeen> {
        if self.only_moved_them {
            return BTreeSet::new();
        }
        let hunks = self.had.iter().chain(&self.left);
        hunks.flat_map(|hunk| &hunk.by).copied().collect()
    }

    /// The lines of its place that lay in no hunk before it. One that stood in a hunk as well is not among them, as nobody
    /// could tell which of the two an undo brings back. Nor is an old line of a hunk that it left, as the undo of a reject
    /// makes them: that line went from the live text alone.
    pub fn lines_gone_from_both_texts(&self) -> BTreeSet<String> {
        let is_to_review = |line: &usize| {
            let mut had = self.had.iter();
            had.any(|hunk| (hunk.first_line..hunk.end()).contains(line))
        };
        let place = self.place.first..self.place.end();
        let (to_review, reviewed): (Vec<usize>, Vec<usize>) = place.partition(is_to_review);
        let text = |line| text_of_lines(&self.before, line, 1);
        let still_reviewed = self.left.iter().flat_map(|hunk| hunk.old.iter().cloned());
        let others: BTreeSet<String> = to_review
            .into_iter()
            .map(text)
            .chain(still_reviewed)
            .collect();
        let reviewed = reviewed.into_iter().map(text);
        reviewed.filter(|line| !others.contains(line)).collect()
    }
}

/// The hunks of `before` and of `after` between the first and the last that was not only moved. One is only moved when the
/// edit of `place` takes them there, and the edit back would take them back. One that `place` touches, or that has no new
/// lines and is right beside it, counts as changed: only the record says on which side of the others it was.
fn those_changed(
    before: &[HeldHunk],
    after: &[HeldHunk],
    place: &LineEdit,
) -> (Vec<HeldHunk>, Vec<HeldHunk>) {
    let back = place.back_at(place.first);
    let is_the_same = |(before, after): &(&HeldHunk, &HeldHunk)| {
        before.moved_by(place) == **after
            && after.moved_by(&back) == **before
            && !before.is_beside(place)
            && !after.is_beside(&back)
    };
    let above = before.iter().zip(after).take_while(is_the_same).count();
    let (before, after) = (&before[above..], &after[above..]);
    let from_the_end = before.iter().rev().zip(after.iter().rev());
    let below = from_the_end.take_while(is_the_same).count();
    (
        before[..before.len() - below].to_vec(),
        after[..after.len() - below].to_vec(),
    )
}

/// `place` with the lines of the hunks that it `had` and of those that it `left` as well.
fn with_the_hunks(place: &LineEdit, had: &[HeldHunk], left: &[HeldHunk]) -> LineEdit {
    let hunks = || had.iter().chain(left);
    let first = hunks().fold(place.first, |first, hunk| first.min(hunk.first_line));
    let ends_before = had
        .iter()
        .map(|hunk| hunk.end().saturating_sub(place.end()));
    let ends_after = left
        .iter()
        .map(|hunk| hunk.end().saturating_sub(place.end_after()));
    let more_below = ends_before.chain(ends_after).max().unwrap_or(0);
    let more = place.first - first + more_below;
    LineEdit {
        first,
        taken: place.taken + more,
        put: place.put + more,
    }
}

/// The lines from the first to the last that `change` touches in its `steps`, as one edit.
fn lines_of_the_change(change: &ChangeMade, steps: &[Step]) -> LineEdit {
    let below = |step: &Step| count_of_lines(&step.before) + 1 - step.lines.end();
    let first = steps.iter().map(|step| step.lines.first).min();
    let (Some(first), Some(below)) = (first, steps.iter().map(below).min()) else {
        return LineEdit {
            first: 1,
            taken: 0,
            put: 0,
        };
    };
    LineEdit {
        first,
        taken: count_of_lines(&change.before) + 1 - below - first,
        put: count_of_lines(&change.text) + 1 - below - first,
    }
}

/// The highest line that one of `steps` begins in.
fn first_line_reached(steps: &[Step]) -> usize {
    let lines = steps.iter().map(|step| step.begins_in);
    lines.min().unwrap_or(1)
}
