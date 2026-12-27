//! A row of actions: what one key, click or drag is bound to. It can stop at an action that edits and go
//! on once the core has answered.

use std::collections::VecDeque;

use crate::actions::action::Action;

/// Whether a row goes on after an action, or waits for an answer first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ran {
    GoesOn,
    Pauses,
}

/// The actions of a row that are still to run, the first next.
///
/// With `insert_text x` and `insert_text y` in a row, the second is left while the first waits for
/// its reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    left: VecDeque<Action>,
}

impl Row {
    /// The row of `actions`, none of which has run.
    pub(crate) fn of(actions: Vec<Action>) -> Row {
        Row {
            left: actions.into(),
        }
    }

    /// Takes the next action off the row, or gives `None` when all have run.
    pub(crate) fn take_next(&mut self) -> Option<Action> {
        self.left.pop_front()
    }
}
