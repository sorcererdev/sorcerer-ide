//! Accepting and rejecting what agents changed where the cursor is, in the text itself and with no panel.

use sorcerer_ide::protocol::messages::{
    WireHunk, WireReviewGroup, WireReviewRow, WireRowIs, WireRowSeen,
};

use crate::actions::row::Ran;
use crate::out_of_date::is_up_to_date;
use crate::question::Question;
use crate::review_step::{Decision, ReviewStep};
use crate::to_review::{Margin, MarksOfABlock};
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when no line with the cursor has a mark.
const NOTHING_HERE: &str = "nothing of an agent here";

/// Shown when the text here is not the one that the core spoke of.
pub(super) const CHANGED_JUST_NOW: &str =
    "it changed just now: look again, and press the keys once more";

/// Shown in a file that an agent made and that no block shows all of, and where more than that file would be rejected.
const THE_FILE_IS_NEW: &str = "the whole file is new: space r decides on it";

/// Shown where a change has lines that no block shows. Nobody decides on what they cannot see.
const IT_GOES_ON_UNSEEN: &str = "the change goes on where no block shows it: space r decides on it";

/// A line that a selection is on, with the mark that a person sees before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MarkHere {
    file: String,
    /// The number of the last change that the text had when the key was pressed.
    change: u64,
    line: usize,
    margin: Margin,
}

impl View {
    /// Has each change that is marked on the lines with the selections accepted or rejected, and nothing else of its
    /// definition: the person decides on what they see.
    ///
    /// The core is asked first which changes these are. Where nothing is marked it is asked nothing. What is typed is one
    /// change up to here, as a reject is one of its own.
    pub(super) fn decide_here(&mut self, decision: Decision) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let marks = self.marks_here();
        if marks.is_empty() {
            self.give_notice(NOTHING_HERE.to_string());
            return Ran::GivesUp;
        }
        self.changes = std::mem::take(&mut self.changes).closed();
        let step = ReviewStep::DecideHere { decision, marks };
        self.exchange.ask_about_the_review(step);
        Ran::Pauses
    }

    /// Goes on with the `marks` that the person saw and the changes that the core has in `groups`, the list as it is now.
    /// Where somebody has changed the file since, nothing in it is decided: nobody has read what is there now.
    ///
    /// A file that an agent made is decided on as a whole, where all of it is shown. The person is asked before it is
    /// deleted.
    pub(super) fn decide_on_the_marked(
        &mut self,
        decision: Decision,
        marks: &[MarkHere],
        groups: &[WireReviewGroup],
    ) {
        let rows = groups.iter().flat_map(|group| &group.rows);
        let marked: Vec<(&WireReviewRow, &WireHunk)> = rows
            .flat_map(|row| row.hunks.iter().map(move |hunk| (row, hunk)))
            .filter(|(row, hunk)| marks.iter().any(|mark| mark.is_of(row, hunk)))
            .collect();
        if marked.is_empty() {
            return self.stop_reviewing_saying(CHANGED_JUST_NOW.to_string());
        }
        if let Some(why) = self.why_not_here(decision, &marked) {
            return self.stop_reviewing_saying(why.to_string());
        }
        match new_files(&marked).next() {
            // To reject it is to delete it, and no undo brings it back.
            Some(file) if decision == Decision::Reject => {
                self.open_the_question(Question::about_a_new_file(file));
            }
            _ => {
                let rows = rows_to_decide(&marked);
                let step = ReviewStep::Decide { decision, rows };
                self.exchange.ask_about_the_review(step);
            }
        }
    }

    /// Why a person decides on `marked` in the panel and not here: a part of it is in no block, or a new file would be
    /// deleted together with something else, and the question is about one file.
    fn why_not_here(
        &self,
        decision: Decision,
        marked: &[(&WireReviewRow, &WireHunk)],
    ) -> Option<&'static str> {
        let is_in_part =
            |row: &WireReviewRow| !row.hunks.iter().all(|hunk| self.shows_all_of(row, hunk));
        let first = marked.first().map(|(row, _)| *row);
        let are_more = marked.iter().any(|(row, _)| Some(*row) != first);
        let mut files = new_files(marked);
        if files.any(|row| is_in_part(row) || (are_more && decision == Decision::Reject)) {
            return Some(THE_FILE_IS_NEW);
        }
        let all_is_shown = marked
            .iter()
            .all(|(row, hunk)| self.shows_all_of(row, hunk));
        (!all_is_shown).then_some(IT_GOES_ON_UNSEEN)
    }

    /// Whether each new line of `hunk` is in a block that shows its file as it is now, in the window or scrolled out of
    /// it. Changes on touching lines are one hunk, so one that is marked in `fn one` may go on into `fn two` below it.
    ///
    /// A hunk that only took lines out has no line to look for: the mark that led to it is at its place.
    fn shows_all_of(&self, row: &WireReviewRow, hunk: &WireHunk) -> bool {
        let shows = |line: usize| {
            self.blocks().iter().any(|block| {
                let (first, last) = block.lines;
                block.file == row.file && is_up_to_date(block) && (first..=last).contains(&line)
            })
        };
        (hunk.first_line..hunk.first_line + hunk.new.len()).all(shows)
    }

    /// The marks before the lines that the selections are on, from the first to the last of each.
    fn marks_here(&self) -> Vec<MarkHere> {
        let text = self.text();
        let lines = self.selections().iter().filter_map(|selection| {
            let (first, last) = text.in_order(selection.anchor(), selection.head());
            Some(text.number_of_line_at(first)?..=text.number_of_line_at(last)?)
        });
        lines
            .flatten()
            .filter_map(|number| self.mark_before(number))
            .collect()
    }

    /// The mark before line `number` of the document, if it has one.
    fn mark_before(&self, number: usize) -> Option<MarkHere> {
        let text = self.text();
        let line = text.line(number)?;
        let block = self.block_number(line.at(line.start()).block)?;
        let in_the_document = text.lines_of_the_block(block.number)?;
        let count = in_the_document.len();
        let line = block.lines.0 + number - in_the_document.start;
        let margin = MarksOfABlock::of(block, count, self.blocks()).margin_of(line);
        (margin != Margin::Nothing).then(|| MarkHere {
            file: block.file.clone(),
            change: block.last_change,
            line,
            margin,
        })
    }
}

impl MarkHere {
    /// Whether `hunk` of `row` is what the mark stands for.
    fn is_of(&self, row: &WireReviewRow, hunk: &WireHunk) -> bool {
        let is_the_text_here = row.file == self.file && row.change == self.change;
        let first = hunk.first_line;
        let only_took_out = hunk.new.is_empty();
        is_the_text_here
            && match self.margin {
                Margin::ToReview => (first..first + hunk.new.len()).contains(&self.line),
                Margin::TakenOutAbove => only_took_out && first == self.line,
                Margin::TakenOutBelow => only_took_out && first == self.line + 1,
                Margin::Nothing => false,
            }
    }
}

/// `hunk` of `row` as a row of its own.
fn alone(row: &WireReviewRow, hunk: &WireHunk) -> WireRowSeen {
    WireRowSeen {
        file: row.file.clone(),
        hunks: vec![hunk.number],
        seen: hunk.seen.clone(),
    }
}

/// What of `marked` is to be decided on: each change alone, but a file that an agent made as a whole, and once.
fn rows_to_decide(marked: &[(&WireReviewRow, &WireHunk)]) -> Vec<WireRowSeen> {
    let (of_new_files, others): (Vec<_>, Vec<_>) =
        marked.iter().partition(|(row, _)| is_a_new_file(row));
    let others = others.into_iter().map(|(row, hunk)| alone(row, hunk));
    others
        .chain(new_files(&of_new_files).map(WireReviewRow::as_seen))
        .collect()
}

/// The rows of the new files in `marked`, each once. The changes of one row come together.
fn new_files<'a>(
    marked: &[(&'a WireReviewRow, &'a WireHunk)],
) -> impl Iterator<Item = &'a WireReviewRow> {
    let mut rows: Vec<&WireReviewRow> = marked
        .iter()
        .map(|(row, _)| *row)
        .filter(|row| is_a_new_file(row))
        .collect();
    rows.dedup();
    rows.into_iter()
}

fn is_a_new_file(row: &WireReviewRow) -> bool {
    row.what == WireRowIs::NewFile
}
