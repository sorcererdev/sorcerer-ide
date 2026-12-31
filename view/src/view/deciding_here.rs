//! Accepting and rejecting what agents changed where the cursor is, in the text itself and with no panel.

use sorcerer_ide::protocol::messages::{
    WireHunk, WireReviewGroup, WireReviewRow, WireRowIs, WireRowSeen,
};

use crate::actions::row::Ran;
use crate::out_of_date::is_up_to_date;
use crate::review_step::{Decision, ReviewStep};
use crate::to_review::{Margin, MarksOfABlock};
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when no line with the cursor has a mark.
const NOTHING_HERE: &str = "nothing of an agent here";

/// Shown when the text here is not the one that the core spoke of.
pub(super) const CHANGED_JUST_NOW: &str =
    "it changed just now: look again, and press the keys once more";

/// Shown in a file that an agent made. To reject that is to delete the file, which the panel asks about.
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
            self.stop_reviewing_saying(CHANGED_JUST_NOW.to_string());
        } else if marked.iter().any(|(row, _)| row.what == WireRowIs::NewFile) {
            self.stop_reviewing_saying(THE_FILE_IS_NEW.to_string());
        } else if !marked
            .iter()
            .all(|(row, hunk)| self.shows_all_of(row, hunk))
        {
            self.stop_reviewing_saying(IT_GOES_ON_UNSEEN.to_string());
        } else {
            let rows = marked.into_iter().map(|(row, hunk)| alone(row, hunk));
            let step = ReviewStep::Decide {
                decision,
                rows: rows.collect(),
            };
            self.exchange.ask_about_the_review(step);
        }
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
