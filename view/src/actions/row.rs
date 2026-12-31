//! A row of actions: what one key, click or drag is bound to. It can stop at an action that asks something
//! of the core and go on once the core has answered.

use std::collections::VecDeque;

use crate::actions::action::{Action, OperatorName, PaneAction};
use crate::changes::{Recording, RowDone};
use crate::key_target::KeyTarget;
use crate::keys::mapping::Typed;

/// What a row does after an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ran {
    GoesOn,
    /// It goes on with this action, and then with what is left of it: the prompt's line asked for it.
    GoesOnWith(Action),
    /// It goes on with the recorded change, and then with what is left of it.
    Repeats(Repeated),
    /// An operator took nothing out, as there is nothing between the marks of `()`, and the row
    /// goes on. The heads are where an edit would have left them, though there was none
    /// to ask for: at a line's end, say. They rest once the next action has run.
    GoesOnFromALanding,
    /// It has gone to a match and shown it, as a person who accepts a search does.
    GoesOnFromAMatch,
    /// This operator has nothing selected to act on, and waits for a motion.
    WaitsForAMotion(OperatorName),
    /// It waits for an answer first.
    Pauses,
    /// It waits for an answer first, and then runs this action again: before an undo, an indent that
    /// nobody typed after goes out.
    PausesAndRunsAgain,
    /// It waits for an answer first, and nothing more of it runs then: after `o` on a folder the tree is still open.
    PausesAtItsEnd,
    /// The window is to do this with its panes, and what is left of the row runs in the one that has the keys then.
    GoesOnInAPane(PaneAction),
    /// The action could not do what it is there for, and has said why. Nothing more of the row runs.
    GivesUp,
}

/// The recorded change as a row runs it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Repeated {
    pub actions: Vec<Action>,
    /// The contexts that its actions set, each with the value it had before.
    pub contexts_before: Vec<(String, String)>,
}

/// How things are when a row begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Beginning {
    /// Where a typed character goes.
    pub typed: Typed,
    /// Whether some selection is not empty.
    pub has_a_selection: bool,
}

/// The actions of a row that are still to run, the first next, and what those that ran have done.
///
/// With `insert_text x` and `insert_text y` in a row, the second is left while the first waits for
/// its reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    left: VecDeque<Action>,
    key_target: KeyTarget,
    beginning: Beginning,
    /// What ran, for the record of the change that the row may be part of.
    ran: Recording,
    /// The same of the action that waits for its edit to be made. It has not run if that is refused.
    asked: Recording,
    edited: bool,
    moved_a_head: bool,
    went_to_the_pointer: bool,
    /// The contexts as they were before the row ran a recorded change again, if it did.
    contexts_before: Option<Vec<(String, String)>>,
}

impl Row {
    /// The row of `actions`, none of which has run.
    pub(crate) fn of(actions: Vec<Action>, beginning: Beginning) -> Row {
        Row {
            left: actions.into(),
            key_target: KeyTarget::Current,
            beginning,
            ran: Recording::default(),
            asked: Recording::default(),
            edited: false,
            moved_a_head: false,
            went_to_the_pointer: false,
            contexts_before: None,
        }
    }

    /// Takes the next action off the row, or gives `None` when all have run.
    pub(crate) fn take_next(&mut self) -> Option<Action> {
        self.left.pop_front()
    }

    /// The same row, whose keys were typed for `key_target`.
    pub(crate) fn with_key_target(self, key_target: KeyTarget) -> Row {
        Row { key_target, ..self }
    }

    /// What its keys were typed for. Where that is gone, the edits that are left of it are let go.
    pub(crate) fn key_target(&self) -> KeyTarget {
        self.key_target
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

    /// Puts the recorded change before all that is left.
    pub(crate) fn repeat(&mut self, repeated: Repeated) {
        self.put_all_next(repeated.actions);
        // Before a second one in the row the contexts are as the first has left them.
        self.contexts_before.get_or_insert(repeated.contexts_before);
    }

    /// The next action, which stays on the row.
    pub(crate) fn next(&self) -> Option<&Action> {
        self.left.front()
    }

    /// Takes all that is left off the row, for an operator to have it wait.
    pub(crate) fn take_all(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.left).into()
    }

    /// `step` has run.
    pub(crate) fn has_run(&mut self, step: Recording) {
        self.ran = std::mem::take(&mut self.ran).followed_by(step);
    }

    /// `step` has asked for something, and the row waits for the answer.
    pub(crate) fn has_asked(&mut self, step: Recording) {
        self.asked = step;
    }

    /// The core has made an edit that the row asked for: the step that asked has run.
    pub(crate) fn has_edited(&mut self) {
        self.edited = true;
        let step = std::mem::take(&mut self.asked);
        self.has_run(step);
    }

    /// An action of the row that is there to move a head has run.
    pub(crate) fn has_moved_a_head(&mut self) {
        self.moved_a_head = true;
    }

    /// An action of the row that is there to have a head go to the pointer has run.
    pub(crate) fn has_gone_to_the_pointer(&mut self) {
        self.moved_a_head = true;
        self.went_to_the_pointer = true;
    }

    /// Whether what is selected now was so before the row began, and is not its own doing. The key `d`
    /// of a mapping may select a word and then delete it.
    pub(crate) fn found_what_is_selected(&self) -> bool {
        self.beginning.has_a_selection || !self.moved_a_head
    }

    /// The contexts that the row is to put back at its end: those that a repeat set, when it had a person
    /// type who did not before. There are none for any other row.
    pub(crate) fn contexts_to_put_back(&self) -> &[(String, String)] {
        match &self.contexts_before {
            Some(before) if self.beginning.typed != Typed::IntoTheText => before,
            _ => &[],
        }
    }

    /// What the row did, now that it has ended and a typed character goes where `typed_after` says.
    pub(crate) fn done(&self, typed_after: Typed) -> RowDone {
        RowDone {
            edited: self.edited,
            moved_a_head: self.moved_a_head,
            went_to_the_pointer: self.went_to_the_pointer,
            repeated: self.contexts_before.is_some(),
            typed_before: self.beginning.typed,
            typed_after,
        }
    }

    /// What ran of it, for the record of its change.
    pub(crate) fn into_what_ran(self) -> Recording {
        self.ran
    }
}
