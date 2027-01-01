//! Going over to the other pane: what a view leaves to the other one, and what the notes do as they come and go.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::{Action, PaneAction};
use crate::buffers::{Buffer, HandedOver};
use crate::exchange::InLine;
use crate::opening::Opening;
use crate::role_header::is_code;
use crate::view::View;

impl View {
    /// Which buffer the view is of.
    pub fn buffer(&self) -> Buffer {
        self.to_show.buffer()
    }

    /// The window is to do `to`, and a row of actions goes on with those that are `left` of it where the keys are then.
    /// Nothing more is taken here until that is done, which it is after this input.
    pub(crate) fn go_on_in_a_pane(&mut self, to: PaneAction, left: Vec<Action>) {
        self.left_to_the_other = Some((to, left));
    }

    /// What the window is to do with its panes, when a key has said so, and what is to go on where the keys are then. The
    /// keys that are in line here were pressed for that one. A click among them has no place there.
    pub(crate) fn hand_over(&mut self) -> Option<HandedOver> {
        let (to, row) = self.left_to_the_other.take()?;
        Some(HandedOver {
            to,
            row,
            keys: self.exchange.take_the_keys_in_line(),
            register: self.register.clone(),
        })
    }

    /// A click gives the keys to the other pane, that of `buffer`. What is open here at the cursor is given up, and so are
    /// a question and what the keys have begun. What was pressed before the click and waits is still done here.
    pub(crate) fn hand_over_by_a_click(&mut self, buffer: Buffer) -> HandedOver {
        self.give_up_the_composition();
        self.run(match self.prompt() {
            Some(_) => Action::PromptCancel,
            None => Action::Cancel,
        });
        if self.prompt().is_some() {
            self.set_prompt(None);
        }
        HandedOver {
            to: PaneAction::To(buffer),
            row: Vec::new(),
            keys: Vec::new(),
            register: self.register.clone(),
        }
    }

    /// Goes on with what the other view left. What cannot be done yet waits in line, as if it was pressed here.
    pub(crate) fn take_over(&mut self, handed_over: HandedOver) {
        self.register = handed_over.register;
        let row = handed_over.row.into_iter().map(InLine::Action);
        for next in row.chain(handed_over.keys) {
            self.exchange.put_in_line(next);
        }
        self.go_on_after_an_input();
    }

    /// Closes a panel that is open here, as the other pane has the keys now: no panel is seen without them. What was typed
    /// for its rows and is still in line is let go.
    pub(crate) fn close_a_panel_without_the_keys(&mut self) {
        if self.has_a_panel_open() {
            self.exchange.let_go_of_the_keys_in_line();
            self.close_the_panel();
        }
    }

    /// Has the core open the notes once more where it refused that before. What is typed meanwhile may be on its way, so
    /// notes without a block are not asked for again.
    pub(crate) fn ask_for_missing_notes(&mut self) {
        if self.has_opened() && !self.knows_its_blocks {
            self.opening = Opening::of_the_notes();
        }
    }

    /// The person goes to the notes, where the answers to what they asked here are, or comes from there.
    pub(crate) fn have_the_answers_seen(&mut self) {
        self.tasks.have_the_answers_seen();
    }

    /// The person leaves the notes. They are saved where there is something to save and a core to save it, and only a refusal
    /// of that is said: no key has asked for it. Code that they show is not saved with them, as only the save key does that.
    pub(crate) fn save_the_notes(&mut self) {
        self.is_left = true;
        // What is on its way to the core is not marked as unsaved yet.
        let may_be_unsaved =
            self.blocks().iter().any(may_hold_an_unsaved_note) || !self.exchange.is_settled();
        if self.has_opened() && may_be_unsaved {
            self.run(Action::SaveNotes);
        }
    }

    /// The person is here again.
    pub(crate) fn have_the_person_back(&mut self) {
        self.is_left = false;
    }
}

/// Whether `block` is an unsaved note, or has blocks folded away under it: the view is not told whether one of those is
/// unsaved, and the core saves only what is.
fn may_hold_an_unsaved_note(block: &WireBlock) -> bool {
    let role = block.role.as_deref();
    let is_a_note = !role.is_some_and(is_code);
    (block.unsaved && is_a_note) || role.is_some_and(|role| role.folded)
}
