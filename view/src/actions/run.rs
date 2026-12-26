//! Running actions: which can run now, and what each does to the view.
//!
//! An action has one arm in [`can_run`] and one in [`run`]. The work itself is elsewhere: an arm
//! only calls it.

use crate::actions::action::Action;
use crate::view::View;

/// Whether `action` can run now: it has what it needs. `move down` needs a cursor, so it cannot run
/// in a document with no text, `select inside (` needs a pair around a cursor or after it, and
/// `set pane left` needs a mapping that declared `pane` with `left`. An action that wants a
/// character and has none cannot run.
pub fn can_run(action: &Action, view: &View) -> bool {
    if action.wants_a_character() {
        return false;
    }
    let has_a_cursor = !view.selections().is_empty();
    match action {
        Action::Move(_) | Action::Extend(_) | Action::Collapse(_) => has_a_cursor,
        Action::Select(object) => has_a_cursor && view.has_an_object_to_select(object),
        Action::Set { context, value } => view.whole_context().can_be_set(context, value),
        Action::Cancel => true,
        Action::Operator(_)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::ShowKeys
        | Action::AskAction
        | Action::InsertText(_)
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::PlaceCursor
        | Action::DragSelection
        | Action::ScrollWithWheel
        | Action::Quit => false,
    }
}

/// Runs `actions` in order. The list stops at the first that cannot run when its turn comes, and
/// the status row names it: `move down`, `prompt_accept`, `move down` with the prompt closed moves
/// one line and says `prompt_accept cannot run now`.
///
/// After each action the heads rest where the settings now in force let them, and the first is
/// shown.
pub(crate) fn run_in_order(actions: &[Action], view: &mut View) {
    for action in actions {
        if !can_run(action, view) {
            return view.give_notice(cannot_run_text(action));
        }
        run(action, view);
        view.rest_the_heads();
        view.show_the_head();
    }
}

/// Runs one action that can run.
fn run(action: &Action, view: &mut View) {
    match action {
        Action::Move(target) => view.move_selections(target),
        Action::Extend(target) => view.extend_selections(target),
        Action::Select(object) => view.select_objects(object),
        Action::Collapse(end) => view.collapse_selections(*end),
        Action::Set { context, value } => view.set_context(context, value),
        Action::Cancel => view.drop_the_keys_so_far(),
        Action::Operator(_)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::ShowKeys
        | Action::AskAction
        | Action::InsertText(_)
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::PlaceCursor
        | Action::DragSelection
        | Action::ScrollWithWheel
        | Action::Quit => unreachable!("`can_run` refuses `{}`, not built yet", action.text()),
    }
}

fn cannot_run_text(action: &Action) -> String {
    format!("{} cannot run now", action.text())
}
