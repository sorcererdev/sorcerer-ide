//! What a person does in the panel of what agents changed, and what the core says to it.

use std::collections::BTreeSet;

use sorcerer_ide::protocol::messages::{
    Answer, Reply, WireBlock, WireBlockChange, WireProgress, WireReviewGroup, WireReviewRow,
    WireRowRefused, WireRowSeen, WireTask,
};

use crate::actions::action::PanelAction;
use crate::actions::edits::Landing;
use crate::actions::row::Ran;
use crate::choosing::last_part;
use crate::exchange::Way;
use crate::keys::built_in::REVIEW_PANEL;
use crate::keys::key_state::OpenPanel;
use crate::review_panel::{Left, ReviewPanel, ToDecide};
use crate::review_rows::joined_text;
use crate::review_step::{Decision, PlaceInAFile, ReviewStep, place_of};
use crate::selections::position::Position;
use crate::to_review::SaidToReview;
use crate::view::View;
use crate::view::deciding_here::CHANGED_JUST_NOW;

use crate::view::given_indents::DoneWith;

/// Shown when the core answers with something else than was asked for, which it never does.
const NO_ANSWER_ABOUT_THE_REVIEW: &str = "the core did not say what is to review";

/// Said where a place is in no block and no node with it can be added.
const NOTHING_CAN_BE_ADDED: &str =
    "that line cannot be shown: its file does not parse now, or other blocks of it are in the way";

/// The most files that the status row names. More are counted.
const MOST_FILES_NAMED: usize = 3;

/// The rejects of this window, for the status row to name the files when one is taken back: the group that the old
/// lines were typed in, and the files.
pub(super) type Rejects = Vec<(u64, Vec<String>)>;

impl View {
    // --- What the keys do ---

    pub(super) fn run_in_the_review(&mut self, action: PanelAction) -> Ran {
        match action {
            PanelAction::ReadAgain => return self.read_what_is_to_review(),
            PanelAction::Accept => return self.decide(Decision::Accept),
            PanelAction::Reject => return self.decide(Decision::Reject),
            PanelAction::GoToCode => return self.go_to_the_code_of_the_row(),
            PanelAction::Row(step) => self.in_the_panel(|panel| panel.go(step)),
            PanelAction::OpenRow => self.in_the_panel(ReviewPanel::open_or_close),
            PanelAction::StopTask => return self.stop_the_task(),
            PanelAction::Review
            | PanelAction::Tree
            | PanelAction::History
            | PanelAction::BringBack
            | PanelAction::GoIn
            | PanelAction::GoOut
            | PanelAction::TakeRow
            | PanelAction::ToggleRow
            | PanelAction::RowAtPointer
            | PanelAction::Close => {}
        }
        Ran::GoesOn
    }

    pub(super) fn in_the_panel(&mut self, act: impl FnOnce(&mut ReviewPanel)) {
        if let Some(panel) = self.keys.review_panel_mut() {
            act(panel);
        }
    }

    /// Has the core give the list, to open the panel or to show in it anew. What is typed is one change up to here: a
    /// reject is one of its own. An indent that nobody typed after goes out first, as before an undo.
    pub(super) fn read_what_is_to_review(&mut self) -> Ran {
        if !self.has_keys_for_the_panel(REVIEW_PANEL) {
            return Ran::GivesUp;
        }
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        self.changes = std::mem::take(&mut self.changes).closed();
        self.exchange.ask_about_the_review(ReviewStep::Read);
        Ran::Pauses
    }

    fn decide(&mut self, decision: Decision) -> Ran {
        let Some(panel) = self.keys.review_panel() else {
            return Ran::GivesUp;
        };
        match panel.to_decide(decision) {
            ToDecide::Now(rows) => self.have_the_rows_decided(decision, rows),
            ToDecide::Ask(question) => {
                self.open_the_question(question);
                Ran::GoesOn
            }
            ToDecide::Nothing(why) => {
                self.give_notice(why.to_string());
                Ran::GivesUp
            }
            ToDecide::TakeOut => {
                self.in_the_panel(ReviewPanel::take_out_the_task_at_the_cursor);
                Ran::GoesOn
            }
        }
    }

    pub(super) fn have_the_rows_decided(
        &mut self,
        decision: Decision,
        rows: Vec<WireRowSeen>,
    ) -> Ran {
        let step = ReviewStep::Decide { decision, rows };
        self.exchange.ask_about_the_review(step);
        Ran::Pauses
    }

    /// Has the core stop the agent of the task at the cursor. The end comes as a push, once the program is gone.
    fn stop_the_task(&mut self) -> Ran {
        let panel = self.keys.review_panel();
        let task = panel.and_then(ReviewPanel::task_to_stop);
        let Some(task) = task else {
            return Ran::GoesOn;
        };
        self.exchange
            .ask_about_the_review(ReviewStep::StopTask(task));
        Ran::Pauses
    }

    /// Asks the core where the row at the cursor is now. The list in the panel may be old, and stays as it is.
    fn go_to_the_code_of_the_row(&mut self) -> Ran {
        let Some(panel) = self.keys.review_panel() else {
            return Ran::GivesUp;
        };
        match panel.row_to_go_to() {
            Ok(row) => {
                self.exchange.ask_about_the_review(ReviewStep::Find(row));
                Ran::Pauses
            }
            Err(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    // --- What the core answers ---

    /// Takes the answer to `step`. After a refusal the rows stay, and the keys in line are let go: they were for what
    /// was to come, and in the code or on another row they would do something else.
    pub(super) fn take_the_answer_about_the_review(&mut self, step: ReviewStep, reply: &Reply) {
        match (step, reply) {
            (ReviewStep::ForgetTask(task), Reply::Refused(refusal))
                if refusal.reason == "no_such_task" =>
            {
                self.take_the_task_out(task);
            }
            (_, Reply::Refused(refusal)) => self.stop_reviewing_saying(refusal.text.clone()),
            (ReviewStep::Read, Reply::Ok(Answer::ToReview { groups })) => {
                self.show_the_rows(groups)
            }
            (
                ReviewStep::Decide { decision, .. },
                Reply::Ok(Answer::Accepted { done, changed }),
            ) => {
                self.take_the_rows_out(decision, done, changed);
            }
            (
                ReviewStep::Decide { decision, .. },
                Reply::Ok(Answer::Rejected {
                    done,
                    changed,
                    refused,
                    group,
                    changes,
                }),
            ) => {
                self.take_changes(changes);
                let files = self.take_the_rows_out(decision, done, changed);
                self.rejects.extend(group.map(|group| (group, files)));
                self.say_why_they_stay(refused);
            }
            (ReviewStep::Find(row), Reply::Ok(Answer::ToReview { groups })) => {
                self.go_to_where_it_is_now(&row, groups);
            }
            (ReviewStep::CodeOfTask(task), Reply::Ok(Answer::ToReview { groups })) => {
                self.go_to_the_code_of(task, groups);
            }
            (ReviewStep::ShowOffered(_), Reply::Ok(Answer::OfferedShown { first, gone })) => {
                self.go_to_what_was_offered(first.as_ref(), *gone);
            }
            (
                ReviewStep::DecideHere { decision, marks },
                Reply::Ok(Answer::ToReview { groups }),
            ) => {
                self.decide_on_the_marked(decision, &marks, groups);
            }
            (ReviewStep::GiveBlock(_), Reply::Ok(Answer::TaskGiven { .. })) => {
                self.the_block_was_sent();
            }
            (ReviewStep::NodesOf(place), Reply::Ok(Answer::NodesToAdd(nodes))) => {
                match place.node_to_add(nodes) {
                    Some(node) => {
                        let step = ReviewStep::Add { place, node };
                        self.exchange.ask_about_the_review(step);
                    }
                    None => self.stop_reviewing_saying(NOTHING_CAN_BE_ADDED.to_string()),
                }
            }
            (ReviewStep::Add { place, .. }, Reply::Ok(Answer::BlockAdded { block, .. })) => {
                self.go_to_the_place_in(&place, block);
            }
            (ReviewStep::StopTask(_), Reply::Ok(Answer::TaskStopping)) => {}
            (ReviewStep::ForgetTask(task), Reply::Ok(Answer::TaskForgotten)) => {
                self.take_the_task_out(task);
            }
            (_, Reply::Ok(_)) => self.stop_reviewing_saying(NO_ANSWER_ABOUT_THE_REVIEW.to_string()),
        }
    }

    pub(super) fn stop_reviewing_saying(&mut self, why: String) {
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why);
    }

    /// Opens the panel on `groups`, or shows them in the open one. What was pressed before is for nothing that anybody had
    /// read, and is let go, a click too.
    fn show_the_rows(&mut self, groups: &[WireReviewGroup]) {
        self.exchange.let_go_of_all_in_line();
        self.tasks.have_the_answers_seen();
        let read = ReviewPanel::of(groups, self.tasks.listed(), self.local_time);
        let panel = match self.keys.review_panel() {
            Some(before) => read.in_the_place_of(before),
            None => read,
        };
        self.open_a_panel(OpenPanel::Review(Box::new(panel)));
    }

    /// The rows `done` leave the panel, and those that `changed` since they were read are marked. Then the cursor is not
    /// where the person who typed on expects it, so the keys in line are let go. Gives the files of the rows that went.
    fn take_the_rows_out(
        &mut self,
        decision: Decision,
        done: &[WireRowSeen],
        changed: &[WireRowSeen],
    ) -> Vec<String> {
        let Some(panel) = self.keys.review_panel_mut() else {
            return self.files_decided_on(done, changed);
        };
        panel.mark_as_changed(changed);
        let files = panel.take_out(decision, done);
        if !changed.is_empty() {
            self.exchange.let_go_of_the_keys_in_line();
        }
        files
    }

    /// The files of the rows `done`, which were decided on in the text. With no panel to mark those that `changed`, the
    /// status row says it.
    fn files_decided_on(&mut self, done: &[WireRowSeen], changed: &[WireRowSeen]) -> Vec<String> {
        if !changed.is_empty() {
            self.stop_reviewing_saying(CHANGED_JUST_NOW.to_string());
        }
        let files: BTreeSet<String> = done.iter().map(|row| row.file.clone()).collect();
        files.into_iter().collect()
    }

    /// Has the task go from the panel, which the core does not have any more.
    fn take_the_task_out(&mut self, task: u64) {
        self.tasks.forget(task);
        self.in_the_panel(|panel| panel.take_out_the_task(task));
    }

    fn say_why_they_stay(&mut self, refused: &[WireRowRefused]) {
        if let Some(first) = refused.first() {
            self.stop_reviewing_saying(first.refusal.text.clone());
        }
    }

    // --- Going to the code ---

    /// Goes to `row` in the block that shows it, or has a block of it added first. `groups` is the list as it is now.
    pub(super) fn go_to_where_it_is_now(
        &mut self,
        row: &WireReviewRow,
        groups: &[WireReviewGroup],
    ) {
        match place_of(row, groups) {
            Some(place) => self.go_to_the_place(place),
            None => {
                self.in_the_panel(ReviewPanel::mark_the_row_at_the_cursor);
                self.exchange.let_go_of_the_keys_in_line();
            }
        }
    }

    /// Goes to `place` in the block that shows it, or has a block of it added first.
    pub(super) fn go_to_the_place(&mut self, place: PlaceInAFile) {
        match place.in_one_of(self.blocks()) {
            Some(position) => {
                self.close_the_panel();
                self.exchange.the_paused_row_has_moved_a_head();
                self.land(&[Landing::at(position)]);
            }
            None => self
                .exchange
                .ask_about_the_review(ReviewStep::NodesOf(place)),
        }
    }

    /// The core has added `block`, which shows `place`. The document is read again, as the reply does not say where the
    /// block is among the others, and the cursor then goes there.
    fn go_to_the_place_in(&mut self, place: &PlaceInAFile, block: &WireBlock) {
        self.read_again_and_go_to(place.within(block));
    }

    /// Goes to `position`, in a block that the core may have added just now, once the document was read again.
    pub(super) fn read_again_and_go_to(&mut self, position: Position) {
        self.close_the_panel();
        self.exchange.the_paused_row_has_moved_a_head();
        self.exchange
            .read_again_and_land(vec![Landing::at(position)]);
    }

    // --- What is told meanwhile ---

    pub(super) fn hear_what_is_to_review(&mut self, said: &SaidToReview) {
        let left = if said.has_something() {
            Left::Something
        } else {
            Left::Nothing
        };
        self.in_the_panel(|panel| panel.hear_of(said.file, said.change, left));
        self.document.take_what_is_to_review(said);
    }

    /// The connection has closed. The panel stays: with it gone the next key in it would be for the code. Nobody can say
    /// what the rows are now, and another core gives the groups of its rejects other numbers.
    pub(super) fn keep_the_panel_without_a_core(&mut self) {
        self.in_the_panel(ReviewPanel::is_not_sure_of_the_code);
        self.keep_the_history_without_a_core();
        self.rejects.clear();
    }

    /// The core told of its tasks, all of them: `working` are at work. The headers in the panel go with it, and no row.
    pub(super) fn hear_of_the_tasks(&mut self, working: usize, tasks: &[WireTask]) {
        self.tasks.hear_of(working, tasks);
        self.have_the_panel_follow_the_tasks();
        self.show_what_the_agents_do();
    }

    /// The core told what the agents at work do now, and what they wrote on.
    pub(super) fn hear_of_progress(&mut self, progress: &[WireProgress]) {
        self.tasks.take_progress(progress);
        self.have_the_panel_follow_the_tasks();
        self.show_what_the_agents_do();
    }

    fn have_the_panel_follow_the_tasks(&mut self) {
        if let Some(panel) = self.keys.review_panel_mut() {
            panel.hear_of_the_tasks(self.tasks.listed());
        }
    }

    /// Says in which files the undo or the redo of `group` was, when nobody sees it: while the panel is open, and for a
    /// reject, whose files may be in no block. In the code any other one shows itself, and there is nothing to say.
    pub(super) fn files_turned_text(
        &self,
        way: Way,
        group: u64,
        changes: &[WireBlockChange],
    ) -> Option<String> {
        let reject = self.rejects.iter().find(|(it, _)| *it == group);
        match reject {
            Some((_, files)) => Some(turned_text(way, "a reject", files)),
            None if self.has_a_panel_over_the_text() => {
                Some(turned_text(way, "a change", &self.files_of(changes)))
            }
            None => None,
        }
    }

    /// The files of the blocks that `changes` are of.
    fn files_of(&self, changes: &[WireBlockChange]) -> Vec<String> {
        let is_changed =
            |block: &&WireBlock| changes.iter().any(|change| change.block == block.number);
        let blocks = self.blocks().iter().filter(is_changed);
        let mut files: Vec<String> = blocks.map(|block| block.file.clone()).collect();
        files.sort();
        files.dedup();
        files
    }
}

/// `undid a reject in fixed_clock.rs`, or `made a reject in fixed_clock.rs again`.
fn turned_text(way: Way, what: &str, files: &[String]) -> String {
    let place = match files.len() {
        0 => String::new(),
        1..=MOST_FILES_NAMED => {
            let names = files.iter().map(|file| last_part(file).to_string());
            format!(" in {}", joined_text(names.collect()))
        }
        count => format!(" in {count} files"),
    };
    match way {
        Way::Undo => format!("undid {what}{place}"),
        Way::Redo => format!("made {what}{place} again"),
    }
}
