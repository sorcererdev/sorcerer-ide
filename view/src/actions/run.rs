//! Running actions: which can run now, and what each does to the view.
//!
//! An action has one arm in [`can_run`], one in [`run`] and one that says what it is to a waiting
//! operator. The work itself is elsewhere: an arm only calls it.

use crate::actions::action::{Action, Object, Target};
use crate::register::RegisterName;
use crate::view::View;

/// Whether `action` can run now: it has what it needs. `move down` needs a cursor, so it cannot run
/// in a document with no text, `select inside (` needs a pair around a cursor or after it, `copy`
/// needs a selection that covers something, `count_digit 0` a number to go on with, and
/// `set pane left` a mapping that declared `pane` with `left`. An action that wants a character
/// and has none cannot run.
pub fn can_run(action: &Action, view: &View) -> bool {
    if action.wants_a_character() {
        return false;
    }
    let has_a_cursor = !view.selections().is_empty();
    match action {
        Action::Move(_) | Action::Extend(_) | Action::Collapse(_) | Action::Operator(_) => {
            has_a_cursor
        }
        Action::Select(object) => has_a_cursor && view.has_an_object_to_select(object),
        Action::Copy => view.covered().iter().any(|covered| !covered.is_empty()),
        Action::Register(name) => name.and_then(RegisterName::of).is_some(),
        Action::CountDigit(digit) => *digit > 0 || view.waiting().is_typing_a_number(),
        Action::Set { context, value } => view.whole_context().can_be_set(context, value),
        Action::Cancel => true,
        Action::ShowKeys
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
/// one line and says `prompt_accept cannot run now`. Nothing is left waiting then. The list also
/// stops at an action that only makes a waiting operator give up.
///
/// After each action the heads rest where the settings now in force let them, and the first is
/// shown.
pub(crate) fn run_in_order(actions: &[Action], view: &mut View) {
    for action in actions {
        if !can_run(action, view) {
            view.drop_what_waits();
            return view.give_notice(cannot_run_text(action));
        }
        match view.waiting().operator() {
            None => run(action, view),
            Some(operator) => match ToAnOperator::of(action) {
                ToAnOperator::Motion(target) => view.operate_up_to(operator, target),
                ToAnOperator::Object(object) => view.operate_over(operator, object),
                ToAnOperator::NoMatter => run(action, view),
                ToAnOperator::GiveUpFirst => {
                    view.drop_what_waits();
                    run(action, view);
                }
                ToAnOperator::GiveUpInstead => return view.drop_what_waits(),
            },
        }
        view.rest_the_heads();
        view.show_the_head();
    }
}

/// What an action is to an operator that waits.
enum ToAnOperator<'a> {
    /// The operator takes the text up to the target.
    Motion(&'a Target),
    /// The operator takes the object.
    Object(&'a Object),
    /// The action is run and the operator goes on waiting.
    NoMatter,
    /// The operator is given up, and then the action is run.
    GiveUpFirst,
    /// The operator is given up and the action is not run.
    GiveUpInstead,
}

impl ToAnOperator<'_> {
    fn of(action: &Action) -> ToAnOperator<'_> {
        match action {
            Action::Move(target) | Action::Extend(target) => ToAnOperator::Motion(target),
            Action::Select(object) => ToAnOperator::Object(object),
            Action::CountDigit(_)
            | Action::Register(_)
            | Action::ShowKeys
            | Action::ScrollWithWheel => ToAnOperator::NoMatter,
            Action::Cancel | Action::PlaceCursor | Action::DragSelection => {
                ToAnOperator::GiveUpFirst
            }
            Action::Collapse(_)
            | Action::Operator(_)
            | Action::Copy
            | Action::Set { .. }
            | Action::AskAction
            | Action::InsertText(_)
            | Action::PromptAccept
            | Action::PromptCancel
            | Action::PromptDeleteBack
            | Action::Quit => ToAnOperator::GiveUpInstead,
        }
    }
}

/// Runs one action that can run, with no operator waiting for it.
fn run(action: &Action, view: &mut View) {
    match action {
        Action::Move(target) => view.move_selections(target),
        Action::Extend(target) => view.extend_selections(target),
        Action::Select(object) => view.select_objects(object),
        Action::Collapse(end) => view.collapse_selections(*end),
        Action::Operator(operator) => view.operate(*operator),
        Action::Copy => view.copy_the_selections(),
        Action::Register(name) => {
            if let Some(name) = name.and_then(RegisterName::of) {
                view.wait_for(view.waiting().with_register(name));
            }
        }
        Action::CountDigit(digit) => view.wait_for(view.waiting().with_digit(*digit)),
        Action::Set { context, value } => view.set_context(context, value),
        Action::Cancel => {
            view.drop_the_keys_so_far();
            view.drop_what_waits();
        }
        Action::ShowKeys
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
