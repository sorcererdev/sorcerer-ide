//! Going over to the other buffer: what a view leaves to the other one, and what the notes do as they come and go.

use crate::actions::action::{Action, Target};
use crate::buffers::{Buffer, HandedOver};
use crate::exchange::InLine;
use crate::opening::Opening;
use crate::view::View;

impl View {
    /// Which buffer the view is of.
    pub fn buffer(&self) -> Buffer {
        self.to_show.buffer()
    }

    /// A row of actions goes on in the other buffer with those that are `left` of it. Nothing more is taken here until the
    /// two buffers have changed places, which they do after this input.
    pub(crate) fn go_on_in_the_other_buffer(&mut self, left: Vec<Action>) {
        self.left_to_the_other = Some(left);
    }

    /// Shows the other buffer, with the cursor on this `line` of it: for line 42 the actions of `4 2 G` run there.
    pub(super) fn go_over_to_line(&mut self, line: usize) {
        let digits = line.to_string().into_bytes();
        let count = digits
            .into_iter()
            .map(|digit| Action::CountDigit(digit - b'0'));
        self.go_on_in_the_other_buffer(count.chain([Action::Move(Target::Line)]).collect());
    }

    /// What the other view is to go on with, when a key has said so. The keys that are in line here were pressed for the
    /// other one. A click among them has no place there.
    pub(crate) fn hand_over(&mut self) -> Option<HandedOver> {
        let left = self.left_to_the_other.take()?;
        let actions = left.into_iter().map(InLine::Action);
        let keys = self.exchange.take_the_keys_in_line();
        Some(HandedOver {
            line: actions.chain(keys).collect(),
            register: self.register.clone(),
        })
    }

    /// Goes on with what the other view left. What cannot be done yet waits in line, as if it was pressed here.
    pub(crate) fn take_over(&mut self, handed_over: HandedOver) {
        self.register = handed_over.register;
        for next in handed_over.line {
            self.exchange.put_in_line(next);
        }
        self.go_on_after_an_input();
    }

    /// Has the core make the notes, or show them again, where nothing of them is shown: it refused before, or was asked for
    /// nothing yet.
    pub(crate) fn ask_for_missing_notes(&mut self) {
        if self.has_opened() && self.blocks().is_empty() {
            self.opening = Opening::of_the_notes();
        }
    }

    /// The person went to the notes, where the answers to what they asked here are.
    pub(crate) fn have_the_answers_seen(&mut self) {
        self.tasks.have_the_answers_seen();
    }

    /// Saves the notes, where there are any to save and a core to save them.
    pub(crate) fn save_the_notes(&mut self) {
        if self.has_opened() && !self.blocks().is_empty() {
            self.run(Action::Save);
        }
    }
}
