//! Showing the whole file of a block in its place, and going back to the blocks that it took the place of.

use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock};

use crate::actions::action::Action;
use crate::actions::edits::Landing;
use crate::actions::row::Ran;
use crate::actions::run::cannot_run_text;
use crate::selections::position::Position;
use crate::view::View;
use crate::view::from_core::why_not_done;
use crate::view::given_indents::DoneWith;
use crate::whole_file_step::{LineKept, WholeFileStep};

/// Shown in a whole file that took the place of no block, or only of blocks that cannot be shown any more.
const NOTHING_SMALLER: &str = "there is no smaller block of this file to go back to";

/// Shown when the core answers with something else than the blocks it shows, which it never does.
const NO_ANSWER_ABOUT_THE_BLOCKS: &str = "the core did not say which blocks are shown";

impl View {
    /// Has the whole file of the block with the first head shown in its place, or in a whole file the blocks that it took
    /// the place of. What is pressed meanwhile is for the block that the cursor is in then. An indent that nobody typed
    /// after goes out first, as before a block is taken out.
    pub(crate) fn show_the_whole_file_or_go_back(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        if let Some(why) = self.why_nothing_is_typed_here() {
            self.give_notice(why);
            return Ran::GivesUp;
        }
        let Some(step) = self.whole_file_step() else {
            self.give_notice(cannot_run_text(&Action::WholeFile));
            return Ran::GivesUp;
        };
        self.exchange.ask_for_the_whole_file(step);
        Ran::Pauses
    }

    /// What to ask for with the first head where it is. `None` where there is no head.
    fn whole_file_step(&self) -> Option<WholeFileStep> {
        let head = self.first_head()?;
        let block = self.block_number(head.block)?;
        let rows_above = self.document.rows_above(head);
        Some(WholeFileStep::from(block, head.byte, rows_above))
    }

    /// The text has changed, or was read again. Where the whole file or the blocks of before are asked for and the core has
    /// not answered, the line to stay on is noted again from the first head, which has followed its text: with 3 lines
    /// that an agent put in above, line 118 is line 121.
    ///
    /// Once the list has other blocks the head is in another one than the step is for, and what was noted holds.
    pub(super) fn note_the_line_again(&mut self) {
        let Some(block) = self.exchange.block_of_the_whole_file_step() else {
            return;
        };
        let step = self.whole_file_step();
        if let Some(step) = step.filter(|step| step.block() == block) {
            self.exchange.note_the_whole_file_step_again(step);
        }
    }

    /// Takes the answer to `step`. A refusal is said, and the cursor and what was typed behind it stay in the block that
    /// is still there.
    pub(super) fn take_the_answer_about_the_whole_file(
        &mut self,
        step: WholeFileStep,
        reply: &Reply,
    ) {
        match reply {
            Reply::Ok(Answer::BlockAdded { block, at, .. }) => {
                self.stay_on_the_line_in(step, std::slice::from_ref(block), *at);
            }
            Reply::Ok(Answer::BlockShrunk { shown, .. }) => {
                self.stay_on_the_line_in(step, shown, 0);
            }
            Reply::Refused(refusal) if refusal.reason == "nothing_to_go_back_to" => {
                self.end_the_row_saying(NOTHING_SMALLER.to_string());
            }
            reply => self.end_the_row_saying(why_not_done(reply, NO_ANSWER_ABOUT_THE_BLOCKS)),
        }
    }

    /// The core shows the blocks `shown` now. The document is read again, and the cursor stays on its line of the file.
    /// Where none of them has that line, it goes to `byte` of the first.
    fn stay_on_the_line_in(&mut self, step: WholeFileStep, shown: &[WireBlock], byte: usize) {
        let Some(first) = shown.first() else {
            return self.end_the_row_saying(NO_ANSWER_ABOUT_THE_BLOCKS.to_string());
        };
        let start = Position {
            block: first.number,
            byte,
        };
        let kept = step.into_the_line_kept();
        let landing = kept.within(shown).unwrap_or(start);
        self.exchange.the_paused_row_has_moved_a_head();
        self.exchange.read_again_and_keep_the_line(kept, landing);
    }

    /// The document was read again: leaves the cursor on the line `kept`, as many rows below the top of the window as it
    /// was, and with no such line at `landings`. A block may have been divided since the reply that gave those, so the
    /// line is looked for in the blocks there are now. Nobody has scrolled, so nothing is counted.
    pub(super) fn land_on_the_line_kept(&mut self, kept: Option<LineKept>, landings: Vec<Landing>) {
        let found = kept.and_then(|kept| Some((kept.within(self.blocks())?, kept.rows_above())));
        let Some((at, rows_above)) = found else {
            return self.land_where_the_text_changed(landings);
        };
        self.land_where_the_text_changed(vec![Landing::at(at)]);
        if let Some(rows) = rows_above {
            self.document.stay_below_the_top(at, rows);
        }
    }
}
