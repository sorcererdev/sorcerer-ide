//! What a person does in the panel of the versions of a definition, and what the core says to it.

use sorcerer_ide::protocol::messages::{Reply, Request};

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::history_panel::{HistoryPanel, HistoryStep, PlaceInTheCode};
use crate::keys::built_in::HISTORY_PANEL;
use crate::keys::key_state::OpenPanel;
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Why something of the history is not shown while there is no connection.
const NO_CORE: &str = "the core did not answer";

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
        let panel = HistoryPanel::opening(place, self.local_time);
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
            _ => return Ran::GivesUp,
        };
        self.take_in_the_history(step);
        Ran::GoesOn
    }

    /// Does `step` in the panel, if it is open. Where that asks for something and there is no core, this is said in its
    /// place.
    pub(super) fn take_in_the_history(&mut self, step: HistoryStep) {
        let core_is_gone = self.core_is_gone();
        if let Some(panel) = self.keys.history_panel_mut() {
            panel.take(step);
            if core_is_gone {
                panel.give_up(NO_CORE);
            }
        }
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
        if let Some(panel) = self.keys.history_panel_mut().filter(|_| is_the_latest) {
            panel.take_the_answer(reply);
        }
    }

    /// The connection has closed. The panel stays, with what was read.
    pub(super) fn keep_the_history_without_a_core(&mut self) {
        if let Some(panel) = self.keys.history_panel_mut() {
            panel.give_up(NO_CORE);
        }
    }
}
