//! The list of keys: each binding that could be reached now, with what it does.

use crate::actions::action::Action;
use crate::actions::registry::sentence_of;
use crate::frame::KeyHint;
use crate::keys::lookup::{Found, Press, begins_with, look_up, spelling_of};
use crate::keys::mapping::{Binding, Bound, Layer};

/// The most rows of the window the menu takes. In a tall window a menu of 24 keys takes 23, and one of 3 takes
/// 3. So all 23 keys of the built-in mapping that go on from `space` are in sight in a window of 26 rows or more, and
/// the menu has room for no more of them.
/// Where there are more keys than rows, the last row says how many are left out.
pub const MENU_ROWS: usize = 23;

/// The rows of the window that a list of keys leaves to the text, however many keys it has: the header, and two rows for
/// the line with the cursor to be seen on.
pub const ROWS_LEFT_TO_THE_TEXT: usize = 3;

/// Whether a person has the list open. The menu is shown without that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyListState {
    #[default]
    Closed,
    Open,
}

impl KeyListState {
    pub fn toggled(self) -> KeyListState {
        match self {
            KeyListState::Closed => KeyListState::Open,
            KeyListState::Open => KeyListState::Closed,
        }
    }

    /// The most rows that a list of keys may take of a window of `height` rows. Opened by hand, it may take all
    /// but [`ROWS_LEFT_TO_THE_TEXT`]: 17 of 20, and none of 3. While it is closed the only list there can be is
    /// the menu, which leaves as much to the text and takes [`MENU_ROWS`] at most: 17 of 20, and 23 of 40.
    pub fn most_rows(self, height: usize) -> usize {
        let but_for_the_text = height.saturating_sub(ROWS_LEFT_TO_THE_TEXT);
        match self {
            KeyListState::Open => but_for_the_text,
            KeyListState::Closed => but_for_the_text.min(MENU_ROWS),
        }
    }
}

/// A line for each binding of `active` that could be reached, `active` being the active layers, the
/// later first. The lines are in that order, and within a layer in the order of the file.
///
/// A binding is reached when pressing its keys one after another would run it, as [`look_up`]
/// says. With `g g` in a lower layer it is not there when a later one binds `g g` or `g` to
/// `false`, or to an action that can run. `can_run` says whether an action could run when its keys
/// are pressed; the character it wants is still to come then.
pub fn key_list(active: &[&Layer], can_run: &dyn Fn(&Action) -> bool) -> Vec<KeyHint> {
    bindings_after(&[], active, can_run, &|_| true)
}

/// The same once the keys `begun` have been pressed: only the bindings that go on from them, each
/// with its whole sequence. After `g` there is a line for `g g`, and none for `w`.
///
/// A binding is left out when `is_of_use` says no to its actions. It is still the one its keys
/// reach, so it goes on hiding those below it.
pub fn bindings_after(
    begun: &[Press],
    active: &[&Layer],
    can_run: &dyn Fn(&Action) -> bool,
    is_of_use: &dyn Fn(&[Action]) -> bool,
) -> Vec<KeyHint> {
    active
        .iter()
        .flat_map(|layer| &layer.bindings)
        .filter(|binding| matches!(&binding.bound, Bound::Actions(actions) if is_of_use(actions)))
        .filter_map(|binding| line_of(binding, begun, active, can_run))
        .collect()
}

/// The line for `binding`, or `None` when it does not go on from `begun` or is not reached.
fn line_of(
    binding: &Binding,
    begun: &[Press],
    active: &[&Layer],
    can_run: &dyn Fn(&Action) -> bool,
) -> Option<KeyHint> {
    let Bound::Actions(actions) = &binding.bound else {
        return None;
    };
    let sequence = sequence_from(begun, binding)?;
    let is_waited_for = (begun.len() + 1..sequence.len())
        .all(|length| look_up(active, &sequence[..length], can_run) == Found::Prefix);
    let is_run = match look_up(active, &sequence, can_run) {
        // The very list of this binding: another layer may bind the same keys to equal actions.
        Found::Run(found, _) => std::ptr::eq(found, actions.as_slice()),
        Found::Prefix | Found::Nothing => false,
    };
    (is_waited_for && is_run).then(|| KeyHint {
        keys: spelling_of(&sequence),
        name: binding.name.clone(),
        actions: actions_text(actions),
        sentence: sentences_of(actions),
    })
}

/// `begun`, and then what is still to be pressed of `binding`. `None` when it does not start with
/// `begun` or has nothing after it.
fn sequence_from(begun: &[Press], binding: &Binding) -> Option<Vec<Press>> {
    let goes_on = binding.sequence.len() > begun.len() && begins_with(binding, begun);
    goes_on.then(|| {
        let still_to_come = binding.sequence[begun.len()..].iter().map(Press::of_step);
        begun.iter().cloned().chain(still_to_come).collect()
    })
}

/// `copy, collapse start, set mode x` for a list of three.
fn actions_text(actions: &[Action]) -> String {
    let texts: Vec<String> = actions.iter().map(Action::text).collect();
    texts.join(", ")
}

/// The registry's sentence for each action, in order.
fn sentences_of(actions: &[Action]) -> String {
    let sentences: Vec<&str> = actions.iter().map(sentence_of).collect();
    sentences.join(" ")
}
