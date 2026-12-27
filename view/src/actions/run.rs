//! Running actions: which can run now, and what each does to the view.
//!
//! Six questions are asked of an action, and it has an arm in the function that answers each:
//! what its press gives it ([`has_what_its_press_gives`]), what it needs of the view
//! ([`could_run`]), what it does ([`run`]), what it is to a waiting operator
//! ([`ToAnOperator::of`]), whether it has edits to send ([`edits_the_text`]) and whether the window
//! follows the head after it ([`is_about_the_heads`]). The work itself is elsewhere:
//! an arm of [`run`] only calls it.

use crate::actions::action::{Action, Object, OperatorName, Target};
use crate::actions::row::{Ran, Row};
use crate::actions::typing::Typing;
use crate::effect::Effect;
use crate::prompt::Prompt;
use crate::register::RegisterName;
use crate::view::View;

/// Whether `action` can run now: it has what it needs. `move down` needs a cursor, so it cannot run
/// where no text is shown, `select inside (` needs a pair around a cursor or after it, `copy`
/// needs a selection that covers something, `count_digit 0` a number to go on with,
/// `prompt_accept` an open prompt, and `set pane left` a mapping that declared `pane` with `left`.
/// An action that wants a character and has none cannot run, nor can `place_cursor` when it is not
/// the pointer that asks. No edit can be made while a row waits for the reply to one: only the wheel
/// could ask for it then.
pub fn can_run(action: &Action, view: &View) -> bool {
    let waits_its_turn = view.has_a_paused_row() && edits_the_text(action, view);
    has_what_its_press_gives(action, view) && could_run(action, view) && !waits_its_turn
}

/// Whether what the action reads of the press that runs it is there: a character typed, the place
/// of the pointer, or the rows the wheel turned.
fn has_what_its_press_gives(action: &Action, view: &View) -> bool {
    match action {
        Action::PlaceCursor | Action::DragSelection => view.position_at_the_pointer().is_some(),
        Action::ScrollWithWheel => view.rows_turned().is_some(),
        Action::Move(_)
        | Action::Extend(_)
        | Action::Select(_)
        | Action::Collapse(_)
        | Action::Operator(_)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::DeleteBack
        | Action::ShowKeys
        | Action::AskAction
        | Action::InsertText(_)
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::Quit => !action.wants_a_character(),
    }
}

/// Whether `action` could run if its keys were pressed now, whatever they then give it. The list of
/// keys asks this: `move to_character` could run where there is a cursor, and so could
/// `place_cursor`.
pub(crate) fn could_run(action: &Action, view: &View) -> bool {
    let has_a_cursor = !view.selections().is_empty();
    match action {
        Action::Move(_)
        | Action::Extend(_)
        | Action::Collapse(_)
        | Action::Operator(_)
        | Action::DeleteBack
        | Action::PlaceCursor
        | Action::DragSelection => has_a_cursor,
        Action::Select(object) => has_a_cursor && view.has_an_object_to_select(object),
        Action::Copy => view.covered().iter().any(|covered| !covered.is_empty()),
        Action::Register(name) => name.is_none_or(|name| RegisterName::of(name).is_some()),
        Action::CountDigit(digit) => *digit > 0 || view.waiting().is_typing_a_number(),
        Action::Set { context, value } => view.whole_context().can_be_set(context, value),
        Action::Cancel | Action::ShowKeys | Action::ScrollWithWheel | Action::Quit => true,
        Action::AskAction => view.prompt().is_none(),
        Action::InsertText(_) => view.prompt().is_some() || has_a_cursor,
        Action::PromptAccept | Action::PromptCancel | Action::PromptDeleteBack => {
            view.prompt().is_some()
        }
    }
}

/// Whether `action` would have edits to send, as the view is now.
fn edits_the_text(action: &Action, view: &View) -> bool {
    match action {
        Action::DeleteBack => true,
        Action::InsertText(_) => view.prompt().is_none(),
        Action::Move(_)
        | Action::Extend(_)
        | Action::Select(_)
        | Action::Collapse(_)
        | Action::Operator(_)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::ShowKeys
        | Action::AskAction
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::PlaceCursor
        | Action::DragSelection
        | Action::ScrollWithWheel
        | Action::Quit => false,
    }
}

/// Runs the actions of `row` in order. It ends at the first that cannot run when its turn comes, and
/// the status row names it: `move down`, `prompt_accept`, `move down` with the prompt closed moves
/// one line and says `prompt_accept cannot run now`. Nothing is left waiting then. The row also
/// ends at an action that only makes a waiting operator give up.
///
/// After each action the heads rest where the settings now in force let them. The window follows
/// the first head after an action that is about it, and otherwise stays where it is.
///
/// An action with edits to make pauses the row, and what is left of it is given back, to be run once
/// the core has answered: of `insert_text x`, `insert_text y` that is `insert_text y`. A row that has
/// ended gives `None`.
pub(crate) fn run_in_order(mut row: Row, view: &mut View) -> Option<Row> {
    while let Some(action) = row.take_next() {
        if !can_run(&action, view) {
            view.drop_what_waits();
            view.give_notice(cannot_run_text(&action));
            return None;
        }
        let ran = match view.waiting().operator() {
            None => run(&action, view),
            Some(operator) => run_for_an_operator(&action, operator, view)?,
        };
        if ran == Ran::Pauses {
            return Some(row);
        }
        view.rest_the_heads();
        if is_about_the_heads(&action) {
            view.show_the_head();
        }
    }
    None
}

/// Runs `action` while `operator` waits, or gives `None` when it only makes the operator give up.
fn run_for_an_operator(action: &Action, operator: OperatorName, view: &mut View) -> Option<Ran> {
    match ToAnOperator::of(action) {
        ToAnOperator::Motion(target) => view.operate_up_to(operator, target),
        ToAnOperator::Object(object) => view.operate_over(operator, object),
        ToAnOperator::NoMatter => return Some(run(action, view)),
        ToAnOperator::GiveUpFirst => {
            view.drop_what_waits();
            return Some(run(action, view));
        }
        ToAnOperator::GiveUpInstead => {
            view.drop_what_waits();
            return None;
        }
    }
    Some(Ran::GoesOn)
}

/// Whether an operator waits and running `actions` would do nothing but give it up. After `y` it is
/// so for `ask_action`, and not for `cancel`, which is there to give it up.
pub(crate) fn only_gives_up_an_operator(actions: &[Action], view: &View) -> bool {
    let first = actions.first().map(ToAnOperator::of);
    view.waiting().operator().is_some() && matches!(first, Some(ToAnOperator::GiveUpInstead))
}

/// Whether the window follows the head after `action`: it does after one that moves a head or uses
/// the selections. After the others the cursor may stay off the rows shown, where the wheel left
/// it. After an edit it follows the head once the reply has said where that is, so not here.
fn is_about_the_heads(action: &Action) -> bool {
    match action {
        Action::Move(_)
        | Action::Extend(_)
        | Action::Select(_)
        | Action::Collapse(_)
        | Action::Operator(_)
        | Action::Copy
        | Action::PlaceCursor
        | Action::DragSelection => true,
        Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::DeleteBack
        | Action::ShowKeys
        | Action::AskAction
        | Action::InsertText(_)
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::ScrollWithWheel
        | Action::Quit => false,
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
            | Action::DeleteBack
            | Action::AskAction
            | Action::InsertText(_)
            | Action::PromptAccept
            | Action::PromptCancel
            | Action::PromptDeleteBack
            | Action::Quit => ToAnOperator::GiveUpInstead,
        }
    }
}

/// Runs one action that can run, with no operator waiting for it. One that has edits to make has them
/// sent, and the row pauses.
fn run(action: &Action, view: &mut View) -> Ran {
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
        Action::DeleteBack => return view.have_made(Typing::in_view(view).delete_back()),
        Action::ShowKeys => view.toggle_the_key_list(),
        Action::AskAction => view.set_prompt(Some(Prompt::default())),
        Action::InsertText(text) => {
            let text = text.as_deref().unwrap_or_default();
            if view.prompt().is_none() {
                return view.have_made(Typing::in_view(view).insert(text));
            }
            change_the_prompt(view, |prompt| Some(prompt.with(text)));
        }
        Action::PromptAccept => return run_the_line(view),
        Action::PromptCancel => change_the_prompt(view, |_| None),
        Action::PromptDeleteBack => change_the_prompt(view, Prompt::without_its_last_character),
        Action::PlaceCursor => view.place_the_cursor(),
        Action::DragSelection => view.drag_the_selections(),
        Action::ScrollWithWheel => view.scroll_with_the_wheel(),
        Action::Quit => view.ask_the_window(Effect::CloseWindow),
    }
    Ran::GoesOn
}

/// Puts what `changed` gives in the place of the prompt. When that is `None` the prompt closes with
/// nothing run, and a count or a register typed before it is given up.
fn change_the_prompt(view: &mut View, changed: impl FnOnce(Prompt) -> Option<Prompt>) {
    let prompt = view.prompt().cloned().and_then(changed);
    if prompt.is_none() {
        view.drop_what_waits();
    }
    view.set_prompt(prompt);
}

/// Closes the prompt, and then runs the action its line asks for, as [`View::run`] does. A line
/// that is no action is said by the status row, and an empty one by nothing.
fn run_the_line(view: &mut View) -> Ran {
    let asked = view.action_in_the_prompt();
    view.set_prompt(None);
    match asked {
        Ok(Some(action)) => return view.run_in_the_row(action),
        Ok(None) => view.drop_what_waits(),
        Err(text) => {
            view.drop_what_waits();
            view.give_notice(text);
        }
    }
    Ran::GoesOn
}

fn cannot_run_text(action: &Action) -> String {
    if action.wants_a_character() {
        format!("{} wants a character, which was not given", action.text())
    } else {
        format!("{} cannot run now", action.text())
    }
}
