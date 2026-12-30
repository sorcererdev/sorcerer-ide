//! The lines that agents wrote and no person has reviewed: what the core said of them, and where they are once the
//! view's copy has a change that the core has not spoken of yet.
//!
//! The core tells of each change twice: first the change, and a moment later what is to review after it. In between
//! the marks go through the change here, by the rule for what a person types. A line that the change touched has
//! no mark then. So no mark is ever on another line, and one that is missing comes with what the core says next.

use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireBlock, WireEdit};

use crate::out_of_date::is_up_to_date;

/// What stands in the margin before one line of a block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Margin {
    #[default]
    Nothing,
    /// An agent wrote the line, and no person has reviewed it.
    ToReview,
    /// Agents took lines out just above this one, and put none in their place.
    TakenOutAbove,
    /// The same just below this one, where no block shows the line that is there now, or the file ends.
    TakenOutBelow,
}

/// The marks of one file, by the numbers of its lines, counted from 1.
///
/// With two lines in place of line 36 of version A and `fn at` taken out above line 28, `lines` has `(36, 37)` and
/// `taken_out` has 28.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks<'a> {
    /// The first and the last line of each run of lines that agents wrote.
    pub lines: &'a [(usize, usize)],
    /// The line below each place where they only took lines out.
    pub taken_out: &'a [usize],
}

impl<'a> Marks<'a> {
    /// Those of the file that `block` shows. A text that is not its file's now has none.
    fn of(block: &'a WireBlock) -> Marks<'a> {
        if !is_up_to_date(block) {
            return Marks::default();
        }
        Marks {
            lines: &block.to_review,
            taken_out: &block.taken_out,
        }
    }
}

/// The marks as one block shows them.
///
/// Lines taken out are marked on the line below them. Where no block shows that line, as at the end of a file or below a
/// function that stands alone in the document, the last line above them has the mark. So each place has one, and is
/// counted once, also where one block ends just above another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarksOfABlock<'a> {
    of_the_file: Marks<'a>,
    /// The number of the last line, where lines were taken out just below it and no block shows the line there.
    last_above_a_place: Option<usize>,
}

impl<'a> MarksOfABlock<'a> {
    /// Those of `block`, which is one of `blocks` and shows `count` lines.
    pub(crate) fn of(block: &'a WireBlock, count: usize, blocks: &[WireBlock]) -> Self {
        let of_the_file = Marks::of(block);
        let below = block.lines.0 + count;
        let is_the_last_above_one = count > 0
            && of_the_file.taken_out.contains(&below)
            && !is_shown_by_another(below, block, blocks);
        MarksOfABlock {
            of_the_file,
            last_above_a_place: is_the_last_above_one.then(|| below - 1),
        }
    }

    /// What stands before the line with the number `line`. A line has one mark: a bar comes before a stroke, and one
    /// above the line before one below it.
    pub(crate) fn margin_of(&self, line: usize) -> Margin {
        let Marks { lines, taken_out } = self.of_the_file;
        let has_it = |(first, last): &(usize, usize)| (*first..=*last).contains(&line);
        if lines.iter().any(has_it) {
            Margin::ToReview
        } else if taken_out.contains(&line) {
            Margin::TakenOutAbove
        } else if self.last_above_a_place == Some(line) {
            Margin::TakenOutBelow
        } else {
            Margin::Nothing
        }
    }

    /// The first line of each place that is to review and has a line in `shown`, down the file. A run of lines that
    /// begins above `shown` has the first line of that. Lines taken out just above a run or just below it are one place
    /// with it.
    pub(crate) fn places_in(&self, shown: Range<usize>) -> Vec<usize> {
        let Marks { lines, taken_out } = self.of_the_file;
        let has_a_line =
            |(first, last): &&(usize, usize)| *first < shown.end && *last >= shown.start;
        let runs = lines.iter().filter(has_a_line);
        let taken_out = taken_out.iter().filter(|line| shown.contains(line));
        let has_only_that = |line: &usize| self.margin_of(*line) == Margin::TakenOutBelow;
        let mut places: Vec<usize> = runs
            .map(|(first, _)| *first.max(&shown.start))
            .chain(taken_out.copied())
            .chain(self.last_above_a_place.filter(has_only_that))
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }
}

/// Whether another of `blocks` than `block` shows line `line` of its file.
fn is_shown_by_another(line: usize, block: &WireBlock, blocks: &[WireBlock]) -> bool {
    let mut others = blocks.iter().filter(|other| {
        other.number != block.number && other.file == block.file && is_up_to_date(other)
    });
    others.any(|other| (other.lines.0..=other.lines.1).contains(&line))
}

/// An edit as a change of whole lines: from the line `first` of the file on, `taken` lines go and `put` lines come in
/// their place. A line that is the same before and after, but for its line end, is not in it.
///
/// A letter typed in line 36 is `36, 1, 1`, and a line opened below it `37, 0, 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinesChanged {
    first: usize,
    taken: usize,
    put: usize,
}

impl LinesChanged {
    /// What `edit` did to the lines of `before`, which it made `after`. The first line of the two texts has the number
    /// `first_line` in the file.
    pub(crate) fn by(
        edit: &WireEdit,
        before: &str,
        after: &str,
        first_line: usize,
    ) -> LinesChanged {
        let (start, end) = edit.range;
        let end_after = start + edit.text.len();
        let from = start_of_the_line_at(before, start);
        let (old, new) = if is_a_line_start(before, end) && is_a_line_start(after, end_after) {
            (&before[from..end], &after[from..end_after])
        } else {
            (
                &before[from..end_of_the_line_at(before, end)],
                &after[from..end_of_the_line_at(after, end_after)],
            )
        };
        let line = first_line + before[..from].matches('\n').count();
        LinesChanged::between(line, &lines_of(old), &lines_of(new))
    }

    /// `new` in place of `old`, whose first line has the number `first`, without what is the same at the two ends.
    fn between(first: usize, old: &[&str], new: &[&str]) -> LinesChanged {
        let is_same = |(old, new): &(&&str, &&str)| old == new;
        let above = old.iter().zip(new).take_while(is_same).count();
        let (old, new) = (&old[above..], &new[above..]);
        let from_the_end = old.iter().rev().zip(new.iter().rev());
        let below = from_the_end.take_while(is_same).count();
        LinesChanged {
            first: first + above,
            taken: old.len() - below,
            put: new.len() - below,
        }
    }

    /// The line after the last that goes.
    fn end(&self) -> usize {
        self.first + self.taken
    }

    /// Where a line below is afterwards.
    fn moved(&self, line: usize) -> usize {
        line + self.put - self.taken
    }

    fn does_nothing(&self) -> bool {
        self.taken == 0 && self.put == 0
    }

    /// What is left of the lines from `first` to `last`: those above the change and those below it, which are two runs
    /// where it is between them.
    fn left_of(&self, (first, last): (usize, usize)) -> Vec<(usize, usize)> {
        let is_apart = first >= self.end() || last < self.first;
        if self.does_nothing() || is_apart {
            return vec![self.with_the_change_above((first, last))];
        }
        let above = (first < self.first).then(|| (first, self.first - 1));
        let below = (last >= self.end()).then(|| (self.moved(self.end()), self.moved(last)));
        above.into_iter().chain(below).collect()
    }

    fn with_the_change_above(&self, (first, last): (usize, usize)) -> (usize, usize) {
        if first >= self.end() {
            (self.moved(first), self.moved(last))
        } else {
            (first, last)
        }
    }

    /// Where the place above `line` is afterwards, or `None` where the change goes over it. Lines that are put in at
    /// the very place go below it.
    fn place_after(&self, line: usize) -> Option<usize> {
        if line <= self.first {
            Some(line)
        } else if line >= self.end() {
            Some(self.moved(line))
        } else {
            None
        }
    }
}

/// `block` with its marks taken through `changes`, one after another, which were made to its text. After them its first
/// line has the number `first_line`: more or fewer lines may stand above the block than before. Marks above the block
/// are left out, as nothing says here where they are now.
pub(crate) fn marks_after(
    block: WireBlock,
    changes: &[LinesChanged],
    first_line: usize,
) -> WireBlock {
    let first_before = block.lines.0;
    let to_review = changes.iter().fold(block.to_review, |lines, change| {
        lines
            .into_iter()
            .flat_map(|run| change.left_of(run))
            .collect()
    });
    let taken_out = changes.iter().fold(block.taken_out, |places, change| {
        places
            .into_iter()
            .filter_map(|line| change.place_after(line))
            .collect()
    });
    let with_the_lines_above = |line: usize| line - first_before + first_line;
    let from_the_block_on = to_review
        .into_iter()
        .filter(|(_, last)| *last >= first_before);
    let moved = from_the_block_on.map(|(first, last)| {
        let first = first.max(first_before);
        (with_the_lines_above(first), with_the_lines_above(last))
    });
    let places = taken_out.into_iter().filter(|line| *line >= first_before);
    WireBlock {
        to_review: moved.collect(),
        taken_out: places.map(with_the_lines_above).collect(),
        ..block
    }
}

/// What agents wrote in one file and no person has reviewed, as a push says it: the marks after the change with the
/// number `change`.
#[derive(Clone, Copy, Debug)]
pub struct SaidToReview<'a> {
    pub file: &'a str,
    pub change: u64,
    pub marks: Marks<'a>,
}

impl SaidToReview<'_> {
    /// `block` with these marks where it is of the file, and its text is the one after the change they are of.
    ///
    /// A block with a later change keeps the marks it has: something was to review before that change, so the core says
    /// what is after it too. It says nothing more where nothing was left before it, as after a person accepted all, and
    /// then the block has no marks.
    ///
    /// A block that does not have the change yet, as when a person has accepted lines before the change was told, has
    /// none until it does: these are of the lines of another text. What is left to review is said after the change.
    pub(crate) fn put_in(&self, block: &mut WireBlock) {
        let is_to_be_said_again = block.last_change > self.change && self.has_something();
        if block.file != self.file || is_to_be_said_again {
            return;
        }
        let marks = if block.last_change == self.change {
            self.marks
        } else {
            Marks::default()
        };
        block.to_review = marks.lines.to_vec();
        block.taken_out = marks.taken_out.to_vec();
    }

    /// Whether anything is left to review in the file.
    pub(crate) fn has_something(&self) -> bool {
        self.marks != Marks::default()
    }
}

fn lines_of(text: &str) -> Vec<&str> {
    let lines = text.split_inclusive('\n');
    lines
        .map(|line| line.trim_end_matches(['\r', '\n']))
        .collect()
}

fn start_of_the_line_at(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |line_end| line_end + 1)
}

fn end_of_the_line_at(text: &str, at: usize) -> usize {
    text[at..]
        .find('\n')
        .map_or(text.len(), |line_end| at + line_end + 1)
}

fn is_a_line_start(text: &str, at: usize) -> bool {
    start_of_the_line_at(text, at) == at
}
