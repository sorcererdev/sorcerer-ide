//! Running actions: which can run now, and what each does to the view.
//!
//! An action has one arm in [`can_run`] and one in [`run`]. The work itself is elsewhere: an arm
//! only calls it.

use crate::actions::action::{Action, Target};
use crate::view::View;

/// Whether `action` can run now: it has what it needs. `move down` needs a cursor, so it cannot run
/// in a document with no text, and `set pane left` needs a mapping that declared `pane` with
/// `left`. An action that is not built yet cannot run.
pub fn can_run(action: &Action, view: &View) -> bool {
    match action {
        Action::Move(Target::Up | Target::Down) => !view.selections().is_empty(),
        Action::Set { context, value } => view.whole_context().can_be_set(context, value),
        Action::Cancel => true,
        _ => false,
    }
}

/// Runs `actions` in order. The list stops at the first that cannot run when its turn comes, and
/// the status row names it: `move down`, `prompt_accept`, `move down` with the prompt closed moves
/// one line and says `prompt_accept cannot run now`.
pub(crate) fn run_in_order(actions: &[Action], view: &mut View) {
    for action in actions {
        if !can_run(action, view) {
            return view.give_notice(cannot_run_text(action));
        }
        run(action, view);
    }
}

/// Runs one action that can run.
fn run(action: &Action, view: &mut View) {
    match action {
        Action::Move(target) => view.move_selections(*target),
        Action::Set { context, value } => view.set_context(context, value),
        Action::Cancel => view.drop_the_keys_so_far(),
        // `can_run` refuses every other action, so none comes here.
        _ => {}
    }
}

fn cannot_run_text(action: &Action) -> String {
    format!("{} cannot run now", action.text())
}
