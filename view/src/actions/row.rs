//! A row of actions: what one key, click or drag is bound to. It can stop at an action that asks something
//! of the core and go on once the core has answered.

use std::collections::VecDeque;

use crate::actions::action::{Action, OperatorName};
use crate::changes::RowDone;
use crate::keys::mapping::Typed;

/// What a row does after an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ran {
    GoesOn,
    /// It goes on with this action, and then with what is left of it: the prompt's line asked for it.
    GoesOnWith(Action),
    /// An operator took nothing out, as there is nothing between the marks of `()`, and the row
    /// goes on. The heads are where an edit would have left them, though there was none
    /// to ask for: at a line's end, say. They rest once the next action has run.
    GoesOnFromALanding,
    /// This operator has nothing selected to act on, and waits for a motion.
    WaitsForAMotion(OperatorName),
    /// It waits for an answer first.
    Pauses,
    /// It waits for an answer first, and then runs this action again: before an undo, an indent that
    /// nobody typed after goes out.
    PausesAndRunsAgain,
    /// The action could not do what it is there for, and has said why. Nothing more of the row runs.
    GivesUp,
}

/// The actions of a row that are still to run, the first next, and what those that ran have done.
///
/// With `insert_text x` and `insert_text y` in a row, the second is left while the first waits for
/// its reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    left: VecDeque<Action>,
    edited: bool,
    moved_a_head: bool,
    typed_before: Typed,
}

impl Row {
    /// The row of `actions`, none of which has run. `typed_before` is where a typed character goes now.
    pub(crate) fn of(actions: Vec<Action>, typed_before: Typed) -> Row {
        Row {
            left: actions.into(),
            edited: false,
            moved_a_head: false,
            typed_before,
        }
    }

    /// Takes the next action off the row, or gives `None` when all have run.
    pub(crate) fn take_next(&mut self) -> Option<Action> {
        self.left.pop_front()
    }

    /// Puts `action` before all that is left.
    pub(crate) fn put_next(&mut self, action: Action) {
        self.left.push_front(action);
    }

    /// Puts `actions` before all that is left, in their order: the steps that waited with an operator
    /// run before the rest of the row that gave it a motion.
    pub(crate) fn put_all_next(&mut self, actions: Vec<Action>) {
        actions.into_iter().rev().for_each(|one| self.put_next(one));
    }

    /// The next action, which stays on the row.
    pub(crate) fn next(&self) -> Option<&Action> {
        self.left.front()
    }

    /// Takes all that is left off the row, for an operator to have it wait.
    pub(crate) fn take_all(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.left).into()
    }

    /// The core has made an edit that the row asked for.
    pub(crate) fn has_edited(&mut self) {
        self.edited = true;
    }

    /// An action of the row that is there to move a head has run.
    pub(crate) fn has_moved_a_head(&mut self) {
        self.moved_a_head = true;
    }

    /// What the row did, now that it has ended and a typed character goes where `typed_after` says.
    pub(crate) fn done(&self, typed_after: Typed) -> RowDone {
        RowDone {
            edited: self.edited,
            moved_a_head: self.moved_a_head,
            typed_before: self.typed_before,
            typed_after,
        }
    }
}
