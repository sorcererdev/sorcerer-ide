//! Running actions: which can run now, and what each does to the view.
//!
//! Seven questions are asked of an action, and it has an arm in the function that answers each:
//! what its press gives it ([`has_what_its_press_gives`]), what it needs of the view
//! ([`could_run`]), what it does ([`run`]), what it is to a waiting operator
//! ([`ToAnOperator::of`]), whether it has something to ask of the core ([`asks_the_core`]),
//! what it is to the heads ([`to_the_heads`]) and what it is to the record of a change
//! ([`to_a_record`]). The work itself is elsewhere: an arm of [`run`] only calls it.

use crate::actions::action::{Action, AgentAction, Object, OperatorName, PanelAction, Target};
use crate::actions::row::{Ran, Row};
use crate::actions::typing::Typing;
use crate::buffers::Buffer;
use crate::changes::{EditOn, FirstEdit, Recording};
use crate::choosing::Accepted;
use crate::effect::Effect;
use crate::exchange::Way;
use crate::line_list::LinesAround;
use crate::prompt::{Prompt, WantedOfAnAgent};
use crate::register::is_a_register;
use crate::selections::selection::Selection;
use crate::view::View;
use crate::waiting::WaitingOperator;

/// Whether `action` can run now: it has what it needs. `move down` needs a cursor, so it cannot run
/// where no text is shown, `select inside (` needs a pair around a cursor or after it, `copy`
/// needs a selection that covers something, `register` the name of one that there is, `count_digit 0` a
/// number to go on with, `prompt_accept` an open prompt, and `set pane left` a mapping that declared `pane`
/// with `left`. An action that wants a character and has none cannot run, nor can `place_cursor`
/// when it is not the pointer that asks. Nothing can be asked of the core while a row waits for
/// its answer, or before the document has come: only the wheel could do so then. Nor can anything be
/// while the core is gone.
pub fn can_run(action: &Action, view: &View) -> bool {
    could_run_with_a_core(action, view) && !needs_the_core_that_is_gone(action, view)
}

/// Whether `action` can run now, or could but that the core is gone. Keys are looked up by this, so that
/// they mean the same with no core as with one: `c` on a selection is `change`, which says that the core is
/// gone, and not what a lower layer has for `c`.
pub(crate) fn could_run_with_a_core(action: &Action, view: &View) -> bool {
    let something_waits = view.has_a_paused_row() || view.is_opening();
    let waits_its_turn = something_waits && asks_the_core(action, view);
    has_what_its_press_gives(action, view) && could_run(action, view) && !waits_its_turn
}

/// Whether what the action reads of the press that runs it is there: a character typed, the place
/// of the pointer, or the rows the wheel turned.
fn has_what_its_press_gives(action: &Action, view: &View) -> bool {
    match action {
        Action::PlaceCursor | Action::DragSelection => view.position_at_the_pointer().is_some(),
        Action::ScrollWithWheel => view.rows_turned().is_some(),
        Action::Panel(PanelAction::RowAtPointer) => view.has_the_row_at_the_pointer(),
        Action::Move(_)
        | Action::Extend(_)
        | Action::Select(_)
        | Action::Collapse(_)
        | Action::Operator(_)
        | Action::Copy
        | Action::Delete
        | Action::Change
        | Action::Shift(_)
        | Action::Paste(_)
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::DeleteBack
        | Action::Indent
        | Action::BreakLine
        | Action::OpenLine(_)
        | Action::Undo
        | Action::Redo
        | Action::Repeat
        | Action::Save
        | Action::SaveNotes
        | Action::ShowKeys
        | Action::HideKeys
        | Action::AskAction
        | Action::Search
        | Action::SearchLines
        | Action::HideMatches
        | Action::InsertText(_)
        | Action::InsertClipboard
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::AddToDocument
        | Action::Find(_)
        | Action::NewFile
        | Action::RemoveFromDocument
        | Action::RemoveAllFromDocument
        | Action::WholeFile
        | Action::DeleteDefinition
        | Action::GiveTask
        | Action::Pane(_)
        | Action::AnswerYes
        | Action::ChooseNext
        | Action::ChoosePrevious
        | Action::Panel(_)
        | Action::Agent(_)
        | Action::ChooseTheme
        | Action::Quit => !action.wants_a_character(),
    }
}

/// Whether `action` has something to ask of the core while there is no connection to it. Of `x` and `j`
/// that is so for `x`.
fn needs_the_core_that_is_gone(action: &Action, view: &View) -> bool {
    view.core_is_gone() && asks_the_core(action, view)
}

/// Whether `actions`, which the list of keys has found, would do what they are there for: no operator that
/// waits is only given up for them, and the first does not need a core that is gone.
pub(crate) fn is_of_use(actions: &[Action], view: &View) -> bool {
    let needs_the_core = |first| needs_the_core_that_is_gone(first, view);
    !only_gives_up_an_operator(actions, view) && !actions.first().is_some_and(needs_the_core)
}

/// Whether `action` could run if its keys were pressed now, whatever they then give it. The list of
/// keys asks this: `move to_character` could run where there is a cursor, and so could
/// `place_cursor`. Whether there is a core to ask is left out: [`is_of_use`] says that.
pub(crate) fn could_run(action: &Action, view: &View) -> bool {
    if view.question().is_some() && !may_run_beside_a_question(action) {
        return false;
    }
    if view.has_a_panel_open() && !may_run_beside_a_panel(action, view) {
        return false;
    }
    let has_a_cursor = !view.selections().is_empty();
    match action {
        Action::Move(target) | Action::Extend(target) => {
            has_a_cursor && (!target.is_a_match() || view.has_searched())
        }
        Action::Collapse(_)
        | Action::Operator(_)
        | Action::DeleteBack
        | Action::Indent
        | Action::BreakLine
        | Action::OpenLine(_)
        | Action::PlaceCursor
        | Action::DragSelection => has_a_cursor,
        Action::Select(object) => has_a_cursor && view.has_an_object_to_select(object),
        Action::Copy | Action::Delete | Action::Change => {
            view.covered().iter().any(|covered| !covered.is_empty())
        }
        Action::Paste(_) | Action::Shift(_) => has_a_cursor,
        Action::Register(name) => name.is_none_or(is_a_register),
        Action::CountDigit(digit) => *digit > 0 || view.waiting().is_typing_a_number(),
        Action::Set { context, value } => view.whole_context().can_be_set(context, value),
        Action::Cancel
        | Action::Undo
        | Action::Redo
        | Action::Repeat
        | Action::Save
        | Action::SaveNotes
        | Action::ShowKeys
        | Action::ScrollWithWheel
        | Action::Quit => true,
        Action::HideKeys => view.has_the_key_list_open(),
        Action::HideMatches => view.marks_the_matches(),
        Action::AnswerYes => view.question().is_some(),
        Action::Panel(PanelAction::Review | PanelAction::Tree) => {
            view.prompt().is_none() && !view.has_a_panel_open()
        }
        Action::Panel(PanelAction::History) => {
            has_a_cursor
                && view.prompt().is_none()
                && !view.has_a_panel_open()
                && view.buffer() == Buffer::Code
        }
        Action::Panel(action) => view.has_the_panel_open_for(*action),
        Action::Agent(
            AgentAction::CodeOfTask(_)
            | AgentAction::ShowOffered(_)
            | AgentAction::CodeAt { .. }
            | AgentAction::AskQuestion,
        ) => view.prompt().is_none() && view.buffer() == Buffer::Code,
        Action::Agent(AgentAction::KeepHere | AgentAction::TakeBackHere) => {
            has_a_cursor && view.prompt().is_none()
        }
        Action::Agent(AgentAction::Insert(_)) => {
            view.prompt().is_none() && view.buffer() == Buffer::Notes
        }
        Action::Agent(AgentAction::FirstNote) => {
            view.prompt().is_none() && view.buffer() == Buffer::Notes && view.is_known_to_be_empty()
        }
        Action::Agent(AgentAction::GiveBlock | AgentAction::Fold | AgentAction::MoveBlock(_)) => {
            has_a_cursor && view.prompt().is_none() && view.buffer() == Buffer::Notes
        }
        Action::AskAction
        | Action::Search
        | Action::SearchLines
        | Action::AddToDocument
        | Action::Find(_)
        | Action::NewFile
        | Action::ChooseTheme
        | Action::Pane(_) => view.prompt().is_none(),
        Action::WholeFile | Action::DeleteDefinition | Action::GiveTask => {
            view.prompt().is_none() && view.buffer() == Buffer::Code
        }
        Action::RemoveFromDocument | Action::RemoveAllFromDocument => true,
        Action::InsertText(_) | Action::InsertClipboard => view.prompt().is_some() || has_a_cursor,
        Action::PromptAccept | Action::PromptCancel | Action::PromptDeleteBack => {
            view.prompt().is_some()
        }
        Action::ChooseNext | Action::ChoosePrevious => {
            view.prompt().is_some_and(Prompt::has_a_list)
        }
    }
}

/// Whether `action` can run while the question whether to delete is open: it answers it, or only scrolls. Whatever
/// else a mapping binds then, nothing of it is done behind the question.
fn may_run_beside_a_question(action: &Action) -> bool {
    matches!(
        action,
        Action::AnswerYes | Action::Cancel | Action::ScrollWithWheel
    )
}

/// Whether `action` can run while a panel is open. Over the tree the code can be seen, and a click on it puts the cursor
/// there: `place_cursor` runs also then, and only a click can ask for it.
fn may_run_beside_a_panel(action: &Action, view: &View) -> bool {
    let is_at_the_pointer = *action == Action::PlaceCursor && view.has_the_tree_open();
    is_at_the_pointer || may_run_over_the_text(action)
}

/// Whether `action` can run while a panel is open, which has the keys: it is of the panel, or takes a change back
/// or makes it again, or changes nothing but what is shown and what is on the disk. Whatever else a mapping binds then,
/// nothing of it is done to the code, which nobody sees or which has no cursor.
fn may_run_over_the_text(action: &Action) -> bool {
    matches!(
        action,
        Action::Panel(_)
            | Action::Pane(_)
            | Action::Undo
            | Action::Redo
            | Action::Save
            | Action::SaveNotes
            | Action::AnswerYes
            | Action::Cancel
            | Action::ScrollWithWheel
            | Action::ShowKeys
            | Action::HideKeys
            | Action::Quit
    )
}

/// Whether `action` would have something to ask of the core, as the view is now. A motion does while a
/// `delete`, a `change` or a shift waits for it.
fn asks_the_core(action: &Action, view: &View) -> bool {
    match action {
        Action::Delete
        | Action::Change
        | Action::Shift(_)
        | Action::Paste(_)
        | Action::DeleteBack
        | Action::Indent
        | Action::BreakLine
        | Action::OpenLine(_)
        | Action::Undo
        | Action::Redo
        | Action::Repeat
        | Action::Save
        | Action::SaveNotes
        | Action::AddToDocument
        | Action::Find(_)
        | Action::NewFile
        | Action::RemoveFromDocument
        | Action::RemoveAllFromDocument
        | Action::WholeFile
        | Action::DeleteDefinition
        | Action::GiveTask
        | Action::AnswerYes => true,
        Action::Agent(_) => true,
        Action::InsertText(_) | Action::InsertClipboard => view.prompt().is_none(),
        Action::ChooseNext | Action::ChoosePrevious => view.waits_for_rows(),
        Action::PromptAccept => view.is_choosing() || view.has_an_instruction(),
        Action::Operator(operator) => *operator != OperatorName::Copy,
        Action::Move(_) | Action::Extend(_) | Action::Select(_) => {
            let operator = view.waiting().operator();
            operator.is_some_and(|operator| operator.name != OperatorName::Copy)
        }
        Action::Panel(action) => match action {
            PanelAction::ToggleRow => view.is_on_a_definition_in_the_tree(),
            PanelAction::Review
            | PanelAction::Tree
            | PanelAction::History
            | PanelAction::Accept
            | PanelAction::Reject
            | PanelAction::GoToCode
            | PanelAction::ReadAgain
            | PanelAction::BringBack
            | PanelAction::StopTask
            | PanelAction::TakeRow => true,
            PanelAction::Row(_)
            | PanelAction::OpenRow
            | PanelAction::GoIn
            | PanelAction::GoOut
            | PanelAction::RowAtPointer
            | PanelAction::Close => false,
        },
        Action::Collapse(_)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::ShowKeys
        | Action::HideKeys
        | Action::AskAction
        | Action::Search
        | Action::SearchLines
        | Action::HideMatches
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::PlaceCursor
        | Action::DragSelection
        | Action::ScrollWithWheel
        | Action::Pane(_)
        | Action::ChooseTheme
        | Action::Quit => false,
    }
}

/// How [`run_in_order`] leaves a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowIs {
    /// It waits for an answer.
    Paused,
    /// Nothing more of it runs.
    AtItsEnd,
}

/// Runs the actions of `row` in order. It ends at the first that cannot run when its turn comes, and
/// the status row names it: `move down`, `prompt_accept`, `move down` with the prompt closed moves
/// one line and says `prompt_accept cannot run now`. Where that is because the core is gone, the
/// status row says so already. Nothing is left waiting then. The row also
/// ends at an action that only makes a waiting operator give up, and at a motion that finds it no text.
///
/// After each action the heads rest where the settings now in force let them. The window follows
/// the first head after an action that moves or uses the heads, and otherwise stays where it is. Where
/// an operator took nothing out, or the core has just made an edit, the heads stay where that left
/// them until one more action has run, or the row has ended: a change that takes a line's last word
/// can be typed after at the line's end, once the row has set what lets the head rest there.
///
/// An action that asks something of the core pauses the row. What `row` has left is to be run once the
/// core has answered: of `insert_text x`, `insert_text y` that is `insert_text y`. An action that the
/// prompt's line asks for is the next one of the row. An `undo` with an indent to be taken out first
/// pauses the row for that, and then runs again. So does a `paste` that must first have from the window
/// what the clipboard holds, and an `insert_clipboard`, which then puts an `insert_text` of that next. A
/// `repeat` puts the actions of the recorded change next.
///
/// A copy that leaves the cursor where it was has moved no head: a person who copies a line while they type goes
/// on with their change.
///
/// What runs is kept with the row, for the record of the change it may be part of. An edit counts once
/// the core has made it, and an operator that waits once it has its text.
pub(crate) fn run_in_order(row: &mut Row, view: &mut View) -> RowIs {
    while let Some(action) = row.take_next() {
        if !can_run(&action, view) {
            say_it_cannot_run(&action, view);
            view.drop_what_waits();
            return RowIs::AtItsEnd;
        }
        let step = step_of(&action, row, view);
        let operator = view.waiting().operator().cloned();
        let heads_of_the_operator = operator.as_ref().map(|_| view.heads());
        let ran = match operator {
            None => Some(run(&action, view)),
            Some(operator) => run_for_an_operator(&action, operator, row, view),
        };
        match ran {
            None | Some(Ran::GivesUp) => return RowIs::AtItsEnd,
            Some(Ran::Pauses) => {
                row.has_asked(step);
                return RowIs::Paused;
            }
            Some(Ran::PausesAndRunsAgain) => {
                row.put_next(action);
                return RowIs::Paused;
            }
            Some(Ran::PausesAtItsEnd) => {
                row.take_all();
                return RowIs::Paused;
            }
            Some(Ran::GoesOnInAPane(to)) => {
                view.go_on_in_a_pane(to, row.take_all());
                return RowIs::AtItsEnd;
            }
            Some(Ran::GoesOnFromALanding | Ran::GoesOnFromAMatch) => {
                row.has_run(step);
                row.has_moved_a_head();
                continue;
            }
            Some(Ran::GoesOnWith(next)) => row.put_next(next),
            Some(Ran::Repeats(repeated)) => row.repeat(repeated),
            Some(Ran::WaitsForAMotion(operator)) => have_it_wait(operator, row, view),
            // An edit that goes on without waiting made none: `delete_back` at a text's start.
            Some(Ran::GoesOn) if step.has_an_edit() => {}
            // Nor is a copy that left the cursor where it was part of a change: a repeat would put its text in
            // place of what a person has copied since.
            Some(Ran::GoesOn) if heads_of_the_operator == Some(view.heads()) => {}
            Some(Ran::GoesOn) => row.has_run(step),
        }
        view.rest_the_heads();
        match to_the_heads(&action) {
            ToTheHeads::MovesThem if view.has_left_the_head_behind(&action) => {}
            ToTheHeads::MovesThem if heads_of_the_operator == Some(view.heads()) => {
                view.show_the_head();
            }
            ToTheHeads::MovesThem => {
                row.has_moved_a_head();
                view.show_the_head();
            }
            ToTheHeads::MovesThemToThePointer => {
                row.has_gone_to_the_pointer();
                view.show_the_head();
            }
            ToTheHeads::UsesThem => view.show_the_head(),
            ToTheHeads::NoMatter => {}
        }
    }
    RowIs::AtItsEnd
}

/// Has `operator` wait for a motion or an object. When the next action of `row` gives it one, nothing
/// waits with it. Otherwise all that is left of the row does, and the operator carries it: of
/// `operator change`, `insert_text x` that is `insert_text x`, which runs once the operator has
/// acted.
fn have_it_wait(operator: OperatorName, row: &mut Row, view: &mut View) {
    let is_given_its_text_now = matches!(
        row.next().map(ToAnOperator::of),
        Some(ToAnOperator::Motion(_) | ToAnOperator::Object(_))
    );
    let carried = if is_given_its_text_now {
        Vec::new()
    } else {
        row.take_all()
    };
    let operator = WaitingOperator {
        name: operator,
        carried,
    };
    view.wait_for(view.waiting().clone().with_operator(operator));
}

/// Runs `action` while `operator` waits. Once the operator has its text, the steps that waited with it
/// are the next of `row`. `None` when the operator is given up and the row ends there: at an action
/// that is no motion, and at a motion or an object that finds nothing. Those steps are not run then.
fn run_for_an_operator(
    action: &Action,
    operator: WaitingOperator,
    row: &mut Row,
    view: &mut View,
) -> Option<Ran> {
    let acted = match ToAnOperator::of(action) {
        ToAnOperator::Motion(target) => view.operate_up_to(operator.name, target),
        ToAnOperator::Object(object) => view.operate_over(operator.name, object),
        ToAnOperator::NoMatter => return Some(run(action, view)),
        ToAnOperator::GiveUpFirst => {
            view.drop_what_waits();
            return Some(run(action, view));
        }
        ToAnOperator::GiveUpInstead => None,
    };
    match acted {
        Some(_) => row.put_all_next(operator.carried),
        None => view.drop_what_waits(),
    }
    acted
}

/// Whether an operator waits and running `actions` would do nothing but give it up. After `y` it is
/// so for `set mode visual`, and not for `cancel`, which is there to give it up, or `ask_action`, which opens the prompt.
fn only_gives_up_an_operator(actions: &[Action], view: &View) -> bool {
    let first = actions.first().map(ToAnOperator::of);
    view.waiting().operator().is_some() && matches!(first, Some(ToAnOperator::GiveUpInstead))
}

/// What an action is to the heads. The window follows them after one that moves or uses them. After
/// the others the cursor may stay off the rows shown, where the wheel left it.
enum ToTheHeads {
    /// It is there to move them. While a person types, their next edit then begins another change.
    MovesThem,
    /// The same, to where the pointer is. A repeat has none, and so cannot do it again.
    MovesThemToThePointer,
    UsesThem,
    /// After an edit or an undo the window follows the head once the reply has said where that is, so
    /// not here.
    NoMatter,
}

fn to_the_heads(action: &Action) -> ToTheHeads {
    match action {
        Action::Move(_) | Action::Extend(_) | Action::Select(_) | Action::Collapse(_) => {
            ToTheHeads::MovesThem
        }
        Action::PlaceCursor | Action::DragSelection => ToTheHeads::MovesThemToThePointer,
        Action::Operator(_) | Action::Copy => ToTheHeads::UsesThem,
        Action::Delete
        | Action::Change
        | Action::Shift(_)
        | Action::Paste(_)
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::Set { .. }
        | Action::Cancel
        | Action::DeleteBack
        | Action::Indent
        | Action::BreakLine
        | Action::OpenLine(_)
        | Action::Undo
        | Action::Redo
        | Action::Repeat
        | Action::Save
        | Action::SaveNotes
        | Action::ShowKeys
        | Action::HideKeys
        | Action::AskAction
        | Action::Search
        | Action::SearchLines
        | Action::HideMatches
        | Action::InsertText(_)
        | Action::InsertClipboard
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::AddToDocument
        | Action::Find(_)
        | Action::NewFile
        | Action::RemoveFromDocument
        | Action::RemoveAllFromDocument
        | Action::WholeFile
        | Action::DeleteDefinition
        | Action::GiveTask
        | Action::Pane(_)
        | Action::AnswerYes
        | Action::ChooseNext
        | Action::ChoosePrevious
        | Action::ScrollWithWheel
        | Action::Panel(_)
        | Action::Agent(_)
        | Action::ChooseTheme
        | Action::Quit => ToTheHeads::NoMatter,
    }
}

/// What an action is to the record of a change, which `repeat` runs.
enum ToARecord {
    /// It asks nothing of the text, or asks for what a repeat cannot give: it needs the pointer, or it
    /// acts on a whole change. Nor is `insert_clipboard`: the `insert_text` it puts next is. A copy of what is
    /// selected changes nothing, and a repeat leaves the clipboard to what was copied since.
    NeverInOne,
    /// It is in the record of the change it runs in.
    IsInIt,
    /// So is this, and it edits where the cursor is.
    EditsAtTheCursor,
    /// So is this, and it edits what is selected, if anything is.
    EditsWhatIsSelected,
}

fn to_a_record(action: &Action, view: &View) -> ToARecord {
    match action {
        Action::Move(_)
        | Action::Extend(_)
        | Action::Select(_)
        | Action::Collapse(_)
        | Action::Set { .. }
        | Action::Cancel => ToARecord::IsInIt,
        Action::DeleteBack | Action::BreakLine | Action::OpenLine(_) => ToARecord::EditsAtTheCursor,
        Action::InsertText(_) if view.prompt().is_some() => ToARecord::NeverInOne,
        Action::Operator(OperatorName::Delete | OperatorName::Change | OperatorName::Shift(_))
        | Action::Delete
        | Action::Change
        | Action::Shift(_)
        | Action::Indent
        | Action::Paste(_)
        | Action::InsertText(_) => ToARecord::EditsWhatIsSelected,
        Action::Operator(OperatorName::Copy)
        | Action::Copy
        | Action::Register(_)
        | Action::CountDigit(_)
        | Action::InsertClipboard
        | Action::Undo
        | Action::Redo
        | Action::Repeat
        | Action::Save
        | Action::SaveNotes
        | Action::ShowKeys
        | Action::HideKeys
        | Action::AskAction
        | Action::Search
        | Action::SearchLines
        | Action::HideMatches
        | Action::PromptAccept
        | Action::PromptCancel
        | Action::PromptDeleteBack
        | Action::AddToDocument
        | Action::Find(_)
        | Action::NewFile
        | Action::RemoveFromDocument
        | Action::RemoveAllFromDocument
        | Action::WholeFile
        | Action::DeleteDefinition
        | Action::GiveTask
        | Action::Pane(_)
        | Action::AnswerYes
        | Action::ChooseNext
        | Action::ChoosePrevious
        | Action::PlaceCursor
        | Action::DragSelection
        | Action::ScrollWithWheel
        | Action::Panel(_)
        | Action::Agent(_)
        | Action::ChooseTheme
        | Action::Quit => ToARecord::NeverInOne,
    }
}

/// What is to be recorded of `action`, the next to run, once it has run. With an operator that waits,
/// and that takes its text now, the operator is put before it: `operator change` and then `move line_end`.
fn step_of(action: &Action, row: &Row, view: &View) -> Recording {
    if let Some(operator) = view.waiting().operator()
        && let ToAnOperator::Motion(_) | ToAnOperator::Object(_) = ToAnOperator::of(action)
    {
        let step = Recording::of(vec![Action::Operator(operator.name), action.clone()]);
        return match operator.name {
            OperatorName::Copy => step,
            OperatorName::Delete | OperatorName::Change | OperatorName::Shift(_) => {
                step.with_the_edit(edit_on(EditOn::TheCursor, view))
            }
        };
    }
    let step = Recording::of(vec![as_recorded(action, view)]);
    match to_a_record(action, view) {
        ToARecord::NeverInOne => Recording::default(),
        ToARecord::IsInIt => step,
        ToARecord::EditsAtTheCursor => step.with_the_edit(edit_on(EditOn::TheCursor, view)),
        ToARecord::EditsWhatIsSelected => step.with_the_edit(edit_on(selected_by(row, view), view)),
    }
}

/// `action`, but `change` for an `operator change` that has a selection to act on. Run again where there
/// is none, that says so and ends the row, and does not wait for a motion.
fn as_recorded(action: &Action, view: &View) -> Action {
    match action {
        Action::Operator(operator) if !view.selections().iter().all(Selection::is_empty) => {
            match operator {
                OperatorName::Copy => Action::Copy,
                OperatorName::Delete => Action::Delete,
                OperatorName::Change => Action::Change,
                OperatorName::Shift(way) => Action::Shift(*way),
            }
        }
        _ => action.clone(),
    }
}

/// An edit `on` this, with the count that waits now.
fn edit_on(on: EditOn, view: &View) -> FirstEdit {
    FirstEdit {
        count: view.waiting().count(),
        on,
    }
}

/// What an edit of what is selected is on now.
fn selected_by(row: &Row, view: &View) -> EditOn {
    let covers_text = view.covered().iter().any(|covered| !covered.is_empty());
    if covers_text && row.found_what_is_selected() {
        EditOn::AnEarlierSelection
    } else {
        EditOn::TheCursor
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
            Action::Move(target) | Action::Extend(target) if !target.is_for_an_operator() => {
                ToAnOperator::GiveUpInstead
            }
            Action::Move(target) | Action::Extend(target) => ToAnOperator::Motion(target),
            Action::Select(object) => ToAnOperator::Object(object),
            Action::CountDigit(_)
            | Action::Register(_)
            | Action::ShowKeys
            | Action::HideKeys
            | Action::HideMatches
            | Action::ScrollWithWheel => ToAnOperator::NoMatter,
            // Whatever opens a prompt is here: what is typed after `d /` or `d space n` is for its line. Run as commands it
            // would change the document.
            Action::AskAction
            | Action::Search
            | Action::SearchLines
            | Action::AddToDocument
            | Action::Find(_)
            | Action::NewFile
            | Action::ChooseTheme
            | Action::GiveTask
            | Action::Agent(AgentAction::AskQuestion)
            | Action::Pane(_)
            | Action::Cancel
            | Action::PlaceCursor
            | Action::DragSelection => ToAnOperator::GiveUpFirst,
            Action::Collapse(_)
            | Action::Operator(_)
            | Action::Copy
            | Action::Delete
            | Action::Change
            | Action::Shift(_)
            | Action::Paste(_)
            | Action::Set { .. }
            | Action::DeleteBack
            | Action::Indent
            | Action::BreakLine
            | Action::OpenLine(_)
            | Action::Undo
            | Action::Redo
            | Action::Repeat
            | Action::Save
            | Action::SaveNotes
            | Action::InsertText(_)
            | Action::InsertClipboard
            | Action::PromptAccept
            | Action::PromptCancel
            | Action::PromptDeleteBack
            | Action::RemoveFromDocument
            | Action::RemoveAllFromDocument
            | Action::WholeFile
            | Action::DeleteDefinition
            | Action::AnswerYes
            | Action::ChooseNext
            | Action::ChoosePrevious
            | Action::Panel(_)
            | Action::Agent(_)
            | Action::Quit => ToAnOperator::GiveUpInstead,
        }
    }
}

/// Runs one action that can run, with no operator waiting for it. One that asks something of the
/// core has it sent, and the row pauses.
fn run(action: &Action, view: &mut View) -> Ran {
    if view.lets_go_of_edits() && is_an_edit(action, view) {
        return view.let_go_of_an_edit();
    }
    match action {
        Action::Move(target) => view.move_selections(target),
        Action::Extend(target) => view.extend_selections(target),
        Action::Select(object) => view.select_objects(object),
        Action::Collapse(end) => view.collapse_selections(*end),
        Action::Operator(operator) => return view.operate(*operator),
        Action::Copy => return view.act_on_the_selections(OperatorName::Copy),
        Action::Delete => return view.act_on_the_selections(OperatorName::Delete),
        Action::Change => return view.act_on_the_selections(OperatorName::Change),
        Action::Shift(way) => return view.act_on_the_selections(OperatorName::Shift(*way)),
        Action::Paste(place) => return view.paste(*place),
        Action::Register(_) => view.wait_for(view.waiting().clone().with_a_register()),
        Action::CountDigit(digit) => view.wait_for(view.waiting().clone().with_digit(*digit)),
        Action::Set { context, value } => view.set_context(context, value),
        Action::Cancel => {
            view.close_the_question();
            view.drop_the_pending_keys();
            view.drop_what_waits();
        }
        Action::DeleteBack => return view.delete_back_or_leave(),
        Action::Indent => return view.have_made(Typing::in_view(view).indent()),
        Action::BreakLine => return view.have_made(Typing::in_view(view).break_line()),
        Action::OpenLine(side) => {
            return view.have_made(Typing::in_view(view).open_line(*side));
        }
        Action::Undo => return view.turn_the_changes(Way::Undo),
        Action::Redo => return view.turn_the_changes(Way::Redo),
        Action::Repeat => return view.repeat(),
        Action::Save => return view.save_the_files(),
        Action::SaveNotes => return view.save_the_files_of_the_notes(),
        Action::ShowKeys => view.toggle_the_key_list(),
        Action::HideKeys => view.close_the_key_list(),
        Action::AskAction => view.set_prompt(Some(Prompt::default())),
        Action::Search => view.begin_a_search(),
        Action::SearchLines => view.open_the_list_of_lines(),
        Action::HideMatches => view.hide_the_matches(),
        Action::InsertText(text) => {
            let text = text.as_deref().unwrap_or_default();
            if view.prompt().is_none() {
                return view.have_made(Typing::in_view(view).insert(text));
            }
            change_the_prompt(view, |prompt| Some(prompt.with(text)));
        }
        Action::InsertClipboard => return view.insert_the_clipboard(),
        Action::PromptAccept => return accept_the_prompt(view),
        Action::PromptCancel => change_the_prompt(view, Prompt::back),
        Action::PromptDeleteBack => change_the_prompt(view, Prompt::without_its_last_character),
        Action::AddToDocument => return view.open_the_list_to_add_from(),
        Action::Find(what) => return view.open_the_list_to_find(*what),
        Action::NewFile => return view.ask_for_a_new_file(),
        Action::RemoveFromDocument => return view.take_the_block_out(),
        Action::RemoveAllFromDocument => return view.take_every_block_out(),
        Action::WholeFile => return view.show_the_whole_file_or_go_back(),
        Action::DeleteDefinition => return view.ask_whether_to_delete(),
        Action::GiveTask => return view.ask_for_an_instruction(WantedOfAnAgent::AChange),
        Action::Pane(to) => return Ran::GoesOnInAPane(*to),
        Action::AnswerYes => return view.do_what_was_asked_about(),
        Action::ChooseNext => {
            return choose_a_row(view, LinesAround::next, Prompt::with_the_next_chosen);
        }
        Action::ChoosePrevious => {
            return choose_a_row(
                view,
                LinesAround::previous,
                Prompt::with_the_previous_chosen,
            );
        }
        Action::PlaceCursor => view.place_the_cursor(),
        Action::DragSelection => view.drag_the_selections(),
        Action::ScrollWithWheel => view.scroll_with_the_wheel(),
        Action::Panel(action) => return view.run_in_the_panel(*action),
        Action::Agent(action) => return view.run_about_the_agents(action),
        Action::ChooseTheme => view.open_the_list_of_themes(),
        Action::Quit => view.ask_the_window(Effect::CloseWindow),
    }
    Ran::GoesOn
}

/// Whether `action` is there to change the text, with no operator waiting for it. To take a block out counts as
/// that: a key for a block that is gone takes no other one out. An operator is not one of these until
/// it has its text: it may still wait for a motion. Nor is a paste, which may have lost what it is to go over
/// and then says so. Both let go of their edits themselves. Nor is any action that opens a prompt: what is typed
/// for its line would be commands in the code.
fn is_an_edit(action: &Action, view: &View) -> bool {
    let is_none_yet = matches!(
        action,
        Action::Operator(_)
            | Action::Paste(_)
            | Action::Save
            | Action::SaveNotes
            | Action::AddToDocument
            | Action::Find(_)
            | Action::NewFile
            | Action::GiveTask
            | Action::Agent(AgentAction::AskQuestion)
            | Action::PromptAccept
            | Action::ChooseNext
            | Action::ChoosePrevious
            | Action::Panel(_)
    );
    asks_the_core(action, view) && !is_none_yet
}

/// Puts what `changed` gives in the place of the prompt. When that is `None` the prompt closes with
/// nothing run, and a count typed before it is given up.
fn change_the_prompt(view: &mut View, changed: impl FnOnce(Prompt) -> Option<Prompt>) {
    let prompt = view.take_prompt().and_then(changed);
    if prompt.is_none() {
        view.drop_what_waits();
    }
    view.set_prompt(prompt);
    view.follow_the_line_of_the_search();
}

/// Takes the chosen row where the prompt's line narrows the list to add from, and otherwise runs the line.
///
/// A file has its nodes listed. A node is added, and the list closes. With no row chosen nothing is done. The line
/// of a search is looked for, and in the list of the document's lines the cursor goes to the chosen one. What is chosen
/// of the repository is shown in the document.
fn accept_the_prompt(view: &mut View) -> Ran {
    if view.is_searching() {
        return view.accept_the_search();
    }
    if view.lists_the_lines() {
        return view.go_to_the_chosen_line();
    }
    if view.is_finding() {
        return view.go_to_what_is_chosen();
    }
    if view.is_naming_a_file() {
        return view.make_the_file_that_is_named();
    }
    if view.has_an_instruction() {
        return view.give_the_task();
    }
    match view.prompt().and_then(Prompt::accepted) {
        None => run_the_line(view),
        Some(Accepted::Nothing) => Ran::GoesOn,
        Some(Accepted::AFile(file)) => view.list_the_nodes_of(file),
        Some(Accepted::ANode { file, node }) => view.add_the_node(file, node),
        Some(Accepted::ATheme(name)) => {
            view.take_the_theme(name);
            Ran::GoesOn
        }
    }
}

/// Chooses the next row of the list that is open: `in_the_text` of the document's lines, `in_the_list` of the one to
/// add from and that of the repository. Where the rows are still to come for the line that is typed, it waits for them.
fn choose_a_row(
    view: &mut View,
    in_the_text: fn(&LinesAround) -> Option<usize>,
    in_the_list: fn(Prompt) -> Prompt,
) -> Ran {
    if view.waits_for_rows() {
        return Ran::PausesAndRunsAgain;
    }
    if view.lists_the_lines() {
        view.choose_the_line(in_the_text);
    } else {
        change_the_prompt(view, |prompt| Some(in_the_list(prompt)));
    }
    Ran::GoesOn
}

/// Closes the prompt, and has the row go on with the action its line asks for. A line that is no action
/// is said by the status row, and an empty one by nothing. After either of these nothing is left
/// waiting.
fn run_the_line(view: &mut View) -> Ran {
    let asked = view.action_in_the_prompt();
    view.set_prompt(None);
    match asked {
        Ok(Some(action)) => return Ran::GoesOnWith(action),
        Ok(None) => view.drop_what_waits(),
        Err(text) => {
            view.drop_what_waits();
            view.give_notice(text);
        }
    }
    Ran::GoesOn
}

/// Has the status row name `action`, which cannot run. Where that is because the core is gone, it says
/// that already.
fn say_it_cannot_run(action: &Action, view: &mut View) {
    if !needs_the_core_that_is_gone(action, view) {
        view.give_notice(cannot_run_text(action));
    }
}

pub(crate) fn cannot_run_text(action: &Action) -> String {
    if action.wants_a_character() {
        format!("{} wants a character, which was not given", action.text())
    } else {
        format!("{} cannot run now", action.text())
    }
}
