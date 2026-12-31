//! The blocks that an agent took out of the document and that stay on the screen: which ones, for how long, and what a key
//! does in one.
//!
//! Every block that an agent's list leaves out stays at first, with the last text shown. After each input the view lets go
//! of those that nobody is in, once nothing is begun or in line that may still lead into one. So a block that the cursor is
//! not in goes with the list that says so, and the one with the cursor goes as the cursor leaves it.

use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock};

use crate::actions::action::End;
use crate::actions::edits::PlannedEdits;
use crate::copy::DocumentCopy;
use crate::kept_blocks::KeptBlocks;
use crate::out_of_date::{is_in_the_list, shows_a_text, taken_out, why_out_of_date};
use crate::selections::position::Position;
use crate::selections::selection::Selection;
use crate::selections::selection_set::SelectionSet;
use crate::view::View;
use crate::waiting::Waiting;

/// Who left blocks out of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeftOutBy<'a> {
    /// The agent with this name.
    AnAgent(&'a str),
    /// An agent or anybody else: a document that is read does not say.
    SomebodyNotNamed,
    /// A person, here or in another window, or the core, as where nothing is left of a text.
    AnybodyElse,
}

impl View {
    // --- Which blocks stay ---

    /// Those of `before` that stay though the list `order`, made by `left_out_by`, does not have them: what an agent leaves
    /// out, and what has stayed until now. A block that the person here takes out goes, and so does one that this window
    /// never had a text of. That of an empty file stays like any other.
    pub(super) fn blocks_that_stay<'a>(
        &self,
        before: &'a DocumentCopy,
        order: &[u64],
        left_out_by: LeftOutBy,
    ) -> KeptBlocks<'a> {
        let goes = |block: &WireBlock| {
            let is_had_out_here = self.exchange.has_taken_out(block.number);
            order.contains(&block.number) || is_had_out_here || !shows_a_text(block)
        };
        KeptBlocks::of(before.blocks(), |block| match left_out_by {
            _ if goes(block) => None,
            _ if !is_in_the_list(block) => Some(block.clone()),
            LeftOutBy::AnAgent(by) => Some(taken_out(block, Some(by))),
            LeftOutBy::SomebodyNotNamed => self
                .has_somebody_in(block.number)
                .then(|| taken_out(block, None)),
            LeftOutBy::AnybodyElse => None,
        })
    }

    /// Those that stay once `reply` is taken, which may be the document. That does not say who left a block out of it.
    /// Where it has a list that nobody told of yet, the block of the cursor stays though it is not in it: an agent may
    /// have taken it out. Only that of the cursor does then, as a person may have taken the others out. After another
    /// connection none does, as another core may give the numbers anew.
    pub(super) fn blocks_that_stay_after<'a>(
        &self,
        before: &'a DocumentCopy,
        reply: &Reply,
    ) -> KeptBlocks<'a> {
        let Reply::Ok(Answer::Document(document)) = reply else {
            return self.blocks_that_stay(before, &[], LeftOutBy::AnybodyElse);
        };
        let order: Vec<u64> = document.blocks.iter().map(|block| block.number).collect();
        let left_out_by = if self.has_opened() && before.is_behind(document) {
            LeftOutBy::SomebodyNotNamed
        } else {
            LeftOutBy::AnybodyElse
        };
        self.blocks_that_stay(before, &order, left_out_by)
    }

    /// Lets go of the blocks that stayed and that nobody is in. While something is begun or in line none goes, as it may lead
    /// into one: with `j x` in line the `j` goes into the block below, and the `x` is not to be for the block after that.
    pub(super) fn let_go_of_blocks_that_nobody_is_in(&mut self) {
        if self.is_opening() || self.has_something_begun() {
            return;
        }
        let left: Vec<u64> = self
            .document
            .copy()
            .taken_out()
            .filter(|number| !self.has_somebody_in(*number))
            .collect();
        if !left.is_empty() {
            self.let_go_of_the_blocks(&left);
        }
    }

    /// Whether something waits for the core or for the next key: a row, a key in line, an operator, a count or a sequence.
    fn has_something_begun(&self) -> bool {
        self.exchange.has_a_line()
            || *self.waiting() != Waiting::default()
            || self.keys.pending_keys().is_some()
    }

    /// Whether an end of a selection is in block `number`, also of one that a search which is being typed goes back to.
    fn has_somebody_in(&self, number: u64) -> bool {
        let came_from = self.search.came_from().map(|from| &from.selections);
        let chosen_line = self.search.chosen_line();
        let sets = [Some(&self.selections), came_from].into_iter().flatten();
        let mut selections = sets.flat_map(|set| set.as_slice());
        let is_in_it = |at: Position| at.block == number;
        selections.any(|one| is_in_it(one.anchor()) || is_in_it(one.head()))
            || chosen_line.is_some_and(is_in_it)
    }

    /// Shows the blocks `numbers` no longer. The line of the cursor stays on its row of the window, or as near to that as the
    /// rows allow, and nobody has scrolled.
    pub(super) fn let_go_of_the_blocks(&mut self, numbers: &[u64]) {
        let before = self.document.copy().clone();
        self.keeping_the_head_in_the_window(|view| {
            let seen = view.document.rows_to_hold(view.first_head());
            view.document.let_go_of(numbers, view.colors.as_ref());
            view.hold_the_first_that_is_left(&seen, &before);
            view.carry_the_places(before);
        });
    }

    // --- What a key does in one ---

    /// The block with the first head, if an agent took it out.
    pub(super) fn block_taken_out_here(&self) -> Option<&WireBlock> {
        let block = self.block_number(self.first_head()?.block)?;
        (!is_in_the_list(block)).then_some(block)
    }

    /// Whether `planned` is let go: the cursor or an edit is in a block that an agent took out. The core has no such block,
    /// and an edit elsewhere would be one that nobody saw coming.
    pub(super) fn is_where_nothing_is_typed(&self, planned: &PlannedEdits) -> bool {
        let copy = self.document.copy();
        self.block_taken_out_here().is_some()
            || planned
                .edits
                .iter()
                .any(|edit| copy.is_taken_out(edit.block))
    }

    /// The edits that the row which waits has asked for are not made, as their block went. The row goes on, and so does what
    /// was typed behind it, but for their edits: after `o` a person types on, and the letters are to be no commands.
    pub(super) fn let_go_of_the_edits_asked_for(&mut self) {
        self.exchange.give_up_the_edits();
        self.exchange.what_waits_was_typed_for_what_is_gone();
        self.notice = None;
        self.let_go_of_an_edit();
    }

    /// Leaves each selection empty. One that reaches into a block that an agent took out leaves the cursor there, and not
    /// in the other block, so that what is typed next goes nowhere too.
    pub(super) fn collapse_where_nothing_is_typed(&mut self) {
        let copy = self.document.copy();
        let is_kept_only_by_its_anchor = |one: &Selection| {
            copy.is_taken_out(one.anchor().block) && !copy.is_taken_out(one.head().block)
        };
        let text = self.text();
        let collapsed = |one: &Selection| match is_kept_only_by_its_anchor(one) {
            true => Selection::empty_at(one.anchor()),
            false => one.collapsed_to(End::Head, &text),
        };
        let selections: SelectionSet = self.selections().iter().map(collapsed).collect();
        self.selections = selections;
    }

    /// Why nothing is typed where the cursor is: `task 1 took this block out, so nothing in it can be changed: u brings it
    /// back`. `None` where the core's list has the block.
    pub(super) fn why_nothing_is_typed_here(&self) -> Option<String> {
        let block = self.block_taken_out_here()?;
        let why = why_out_of_date(block)?.refusal_text(&block.file);
        Some(match self.brings_a_block_back_text(block) {
            Some(key) => format!("{why}: {key}"),
            None => why,
        })
    }
}
