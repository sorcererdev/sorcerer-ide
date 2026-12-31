//! What a person does in the panel of the versions of a definition, and what the core says to it.

use sorcerer_ide::protocol::messages::{Answer, Reply, Request};

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::copy::Left;
use crate::history_panel::{HistoryPanel, HistoryStep, PlaceInTheCode, StepsBehind, ToBringBack};
use crate::keys::built_in::HISTORY_PANEL;
use crate::keys::key_state::OpenPanel;
use crate::out_of_date::why_out_of_date;
use crate::view::View;
use crate::view::from_core::{NO_ANSWER_ABOUT_THE_TEXT, NOT_ALL_IS_SHOWN, why_not_done};
use crate::view::given_indents::DoneWith;
use crate::whole_file_step::LineKept;

/// Why something of the history is not shown while there is no connection.
const NO_CORE: &str = "the core did not answer";

/// Said where the version that was to come back is what the code has.
const IS_THERE_ALREADY: &str = "this text is in the code already";

impl View {
    // --- What the keys do ---

    /// Opens the panel on the definition under the first cursor. It is there at once, and its rows come with the core's
    /// answer. Nothing pauses for that: what is pressed next is for the panel, which keeps it until the rows are there, and
    /// `close_panel` closes it in any case.
    ///
    /// An indent that nobody typed after goes out first, and then this runs again.
    pub(super) fn open_the_history(&mut self) -> Ran {
        if !self.has_keys_for_the_panel(HISTORY_PANEL) {
            return Ran::GivesUp;
        }
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let Some(place) = self.place_to_ask_about() else {
            return Ran::GivesUp;
        };
        let mut panel = HistoryPanel::opening(place, self.local_time);
        // The panel opens all the same, as what is pressed next is for it.
        if let Some(why) = self.why_no_history_is_read() {
            panel.give_up(&why);
        }
        self.openings_of_the_history += 1;
        self.open_a_panel(OpenPanel::History(Box::new(panel)));
        Ran::GoesOn
    }

    /// Where the first cursor is, in the text of its block as it is here. `None` without a cursor.
    fn place_to_ask_about(&self) -> Option<PlaceInTheCode> {
        let head = self.first_head()?;
        let block = self.block_number(head.block)?;
        Some(PlaceInTheCode {
            document: self.document.copy().name().to_string(),
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            byte: head.byte,
        })
    }

    pub(super) fn run_in_the_history(&mut self, action: PanelAction) -> Ran {
        let step = match action {
            PanelAction::Row(step) => HistoryStep::Row(step),
            PanelAction::OpenRow => HistoryStep::OpenOrClose,
            PanelAction::ReadAgain => match self.place_to_ask_about() {
                Some(place) => HistoryStep::ReadAgain(place),
                None => return Ran::GivesUp,
            },
            PanelAction::BringBack => return self.bring_back(),
            _ => return Ran::GivesUp,
        };
        self.take_in_the_history(step);
        Ran::GoesOn
    }

    /// Does `step` in the panel, if it is open. Where that asks for something and there is no core, this is said in its
    /// place.
    pub(super) fn take_in_the_history(&mut self, step: HistoryStep) {
        let why_not = self.why_no_history_is_read();
        if let Some(panel) = self.keys.history_panel_mut() {
            panel.take(step);
            if let Some(why) = why_not {
                panel.give_up(&why);
            }
        }
    }

    /// Why the core is asked nothing: there is none, or an agent took the block of the cursor out. `None` where it is asked.
    fn why_no_history_is_read(&self) -> Option<String> {
        if self.core_is_gone() {
            return Some(NO_CORE.to_string());
        }
        let block = self.block_taken_out_here()?;
        Some(why_out_of_date(block)?.header_text())
    }

    // --- What the core is asked, and what it says ---

    /// Whether the core is to be asked for versions, or for the lines of one, or is asked for them now.
    pub(super) fn has_history_due(&self) -> bool {
        let panel = self.keys.history_panel();
        panel.is_some_and(HistoryPanel::has_something_due)
    }

    /// The question of the open panel, when nothing else is to be sent or awaited.
    pub(super) fn next_look_at_the_history(&mut self) -> Option<Request> {
        let question = self.keys.history_panel()?.request()?;
        self.exchange
            .next_look_at_the_history(self.openings_of_the_history, question)
    }

    /// Takes the answer to the panel with the number `opening`. Where that was closed, the answer is for nobody: another
    /// one that is open now asks for itself.
    pub(super) fn show_the_history(&mut self, opening: u64, reply: &Reply) {
        let is_the_latest = opening == self.openings_of_the_history;
        let Some(panel) = self.keys.history_panel_mut().filter(|_| is_the_latest) else {
            return;
        };
        let behind = panel.take_the_answer(reply);
        let has_all = !panel.has_something_due();
        if !self.exchange.waits_for_the_versions() {
            return;
        }
        match behind {
            StepsBehind::AreLetGo => self.end_the_row_for_the_panel(),
            StepsBehind::AreTaken if has_all => self.exchange.no_versions_are_awaited(),
            StepsBehind::AreTaken => {}
        }
    }

    // --- An old version in the code again ---

    /// Has the version at the cursor in the code again, in the place of the definition's text. The panel closes once the
    /// core has done that. What is pressed meanwhile waits, as it is for the code; where nothing comes back it is let go.
    ///
    /// On what is in the code now there is nothing to bring back: the panel closes and nothing is asked. That it is there
    /// is said, as an undo right after would take back what the person did before. Where the panel still waits for its rows,
    /// this runs again once they are there.
    fn bring_back(&mut self) -> Ran {
        if let Some(why) = self.why_no_history_is_read() {
            return self.stay_in_the_history_saying(&why);
        }
        if self.has_history_due() {
            self.exchange.wait_for_the_versions();
            return Ran::PausesAndRunsAgain;
        }
        let here = self.place_to_ask_about();
        let panel = self.keys.history_panel();
        match panel.map(|panel| panel.to_bring_back(here.as_ref())) {
            Some(ToBringBack::Version(request)) => {
                self.changes = std::mem::take(&mut self.changes).closed();
                self.exchange.ask_to_bring_back(request);
                Ran::Pauses
            }
            Some(ToBringBack::WhatIsThere) => {
                self.close_the_panel();
                self.give_notice(IS_THERE_ALREADY.to_string());
                Ran::GoesOn
            }
            Some(ToBringBack::Nothing) | None => {
                self.exchange.let_go_of_the_keys_in_line();
                Ran::GivesUp
            }
        }
    }

    /// The version did not come back, and the panel says `why`. It stays open, and what was pressed for the code is let go:
    /// here or in the text as it was it would do something else. A click in the notes may have closed the panel meanwhile, and
    /// then the status row says it.
    fn stay_in_the_history_saying(&mut self, why: &str) -> Ran {
        match self.keys.history_panel_mut() {
            Some(panel) => panel.refuse(why),
            None => self.give_notice(why.to_string()),
        }
        self.exchange.let_go_of_the_keys_in_line();
        Ran::GivesUp
    }

    /// Takes what became of the version that was to come back.
    pub(super) fn take_what_came_back(&mut self, reply: &Reply) {
        let why = match reply {
            Reply::Ok(Answer::BroughtBack {
                file,
                line,
                group,
                changes,
            }) => {
                let left = self.take_changes(changes);
                self.close_the_panel();
                match group {
                    Some(_) => self.go_to_what_came_back(LineKept::beginning_of(file, *line), left),
                    None => self.give_notice(IS_THERE_ALREADY.to_string()),
                }
                return;
            }
            reply => why_not_done(reply, NO_ANSWER_ABOUT_THE_TEXT),
        };
        self.stay_in_the_history_saying(&why);
        self.end_the_row_for_the_panel();
    }

    /// Puts the cursor on `line`, the first of what came back: at once, or once the document has been read where the copy
    /// could not take the change. With no block that shows it the cursor stays on its text, and that is said.
    fn go_to_what_came_back(&mut self, line: LineKept, left: Left) {
        self.exchange.the_paused_row_has_moved_a_head();
        let here = self.first_head();
        match (left, here) {
            (Left::ToReadAgain, Some(here)) => {
                self.exchange.read_again_and_keep_the_line(line, here);
            }
            (Left::Nothing, _) if line.within(self.blocks()).is_some() => {
                self.land_on_the_line_kept(Some(line), Vec::new());
            }
            _ => self.give_notice(NOT_ALL_IS_SHOWN.to_string()),
        }
    }

    /// The connection has closed. The panel stays, with what was read.
    pub(super) fn keep_the_history_without_a_core(&mut self) {
        let is_bringing_back = self.exchange.is_bringing_back();
        if let Some(panel) = self.keys.history_panel_mut() {
            panel.give_up(NO_CORE);
            if is_bringing_back {
                panel.refuse(NO_CORE);
            }
        }
    }
}
