//! How the keys pressed find what they are bound to, through the layers of a mapping.

use std::fmt;

use crate::actions::action::Action;
use crate::context::Context;
use crate::key_target::KeyTarget;
use crate::keys::built_in::PANEL;
use crate::keys::condition::Test;
use crate::keys::key::{Key, KeyPress};
use crate::keys::mapping::{Binding, Bound, Layer, Mapping, Step};

/// One thing pressed: a key, with the character it typed, if any, or the pointer.
///
/// The `space` key is matched by its name and types a space, so both are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Key {
        key: Key,
        typed: Option<char>,
    },
    /// Some key that types a character no binding names. No input is this: the list of keys looks
    /// up a sequence that ends in `<character>` with it.
    AnyCharacter,
    Click,
    Drag,
    Wheel,
}

impl Press {
    pub fn of(press: &KeyPress) -> Press {
        Press::Key {
            key: press.key(),
            typed: press.typed,
        }
    }

    /// The press that `step` of a binding asks for, for the list of keys to look it up.
    pub(crate) fn of_step(step: &Step) -> Press {
        match step {
            Step::Key(key) => Press::Key {
                key: key.clone(),
                typed: key.types(),
            },
            Step::AnyCharacter => Press::AnyCharacter,
            Step::Click => Press::Click,
            Step::Drag => Press::Drag,
            Step::Wheel => Press::Wheel,
        }
    }

    /// The character it typed: a space for `space`, and `None` for `escape` or a click.
    fn typed(&self) -> Option<char> {
        match self {
            Press::Key { typed, .. } => *typed,
            Press::AnyCharacter | Press::Click | Press::Drag | Press::Wheel => None,
        }
    }

    fn matches(&self, step: &Step) -> bool {
        match (step, self) {
            (Step::Key(bound), Press::Key { key, .. }) => bound == key,
            (Step::AnyCharacter, _) => self.typed().is_some() || *self == Press::AnyCharacter,
            (Step::Click, Press::Click)
            | (Step::Drag, Press::Drag)
            | (Step::Wheel, Press::Wheel) => true,
            _ => false,
        }
    }
}

/// The spelling a mapping uses: `G`, `ctrl-d`, `click`.
impl fmt::Display for Press {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Press::Key { key, .. } => write!(formatter, "{key}"),
            Press::AnyCharacter => formatter.write_str("<character>"),
            Press::Click => formatter.write_str("click"),
            Press::Drag => formatter.write_str("drag"),
            Press::Wheel => formatter.write_str("wheel"),
        }
    }
}

/// A sequence that has begun, and the context as it was at its first key. That context decides
/// which layers serve the whole sequence, whatever changes before its last key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingKeys {
    sequence: Vec<Press>,
    began_in: Context,
    key_target: KeyTarget,
    waited: Waited,
}

/// Whether a sequence that has begun has waited for its next key as long as the view asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waited {
    NotYet,
    LongEnough,
}

/// Which wait for the next key this is, counted from the start of the view. After `g`, `escape` and `g` the
/// second `g` has another wait than the first, so that the end of the first says nothing of the second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeysWait(u64);

impl KeysWait {
    /// The wait that begins after this one.
    pub(crate) fn next(self) -> KeysWait {
        KeysWait(self.0 + 1)
    }
}

impl PendingKeys {
    /// The sequence `begun` with `next` added, or, when none has begun, the one that starts with
    /// `next` in the context `now`.
    pub fn after(begun: Option<PendingKeys>, next: Press, now: &Context) -> PendingKeys {
        match begun {
            Some(begun) => PendingKeys {
                sequence: [begun.sequence, vec![next]].concat(),
                ..begun
            },
            None => PendingKeys {
                sequence: vec![next],
                began_in: now.clone(),
                key_target: KeyTarget::Current,
                waited: Waited::NotYet,
            },
        }
    }

    /// What was pressed, the first first. There is always one.
    pub fn sequence(&self) -> &[Press] {
        &self.sequence
    }

    /// The layers of `mapping` that serve this sequence, the later first.
    pub fn layers<'m>(&self, mapping: &'m Mapping) -> Vec<&'m Layer> {
        active_layers(mapping, &self.began_in)
    }

    /// The keys as a mapping spells them, with a space between two: `g`, or `ctrl-w j`.
    pub fn text(&self) -> String {
        spelling_of(&self.sequence)
    }

    /// The characters typed before the last key, as one text, and that key: `j` and `escape` for
    /// `j escape`. `None` for a key alone, and when one before the last typed no character, as in
    /// `ctrl-w j`.
    pub fn typed_before_the_last(&self) -> Option<(String, &Press)> {
        let (last, before) = self.sequence.split_last()?;
        Some((text_typed_by(before)?, last))
    }

    /// The characters its keys typed, as one text. `None` when one of them typed none.
    pub fn typed(&self) -> Option<String> {
        text_typed_by(&self.sequence)
    }

    /// What the sequence was typed for: a text that is gone, when one of its keys was.
    pub(crate) fn key_target(&self) -> KeyTarget {
        self.key_target
    }

    /// The same keys, now that the text they were typed for is gone.
    pub(crate) fn for_a_gone_target(self) -> PendingKeys {
        PendingKeys {
            key_target: KeyTarget::Gone,
            ..self
        }
    }

    /// Whether the keys have waited long enough for the menu to show what goes on with them.
    pub(crate) fn have_waited(&self) -> bool {
        self.waited == Waited::LongEnough
    }

    /// The same keys, now that they have waited. A key that goes on with them keeps that.
    pub(crate) fn once_waited(self) -> PendingKeys {
        PendingKeys {
            waited: Waited::LongEnough,
            ..self
        }
    }
}

/// The text of `keys` that each typed a character, or `None` when one did not, or there is none.
fn text_typed_by(keys: &[Press]) -> Option<String> {
    let text: String = keys.iter().map(Press::typed).collect::<Option<_>>()?;
    (!text.is_empty()).then_some(text)
}

/// The layers of `mapping` whose conditions hold in `context`, the later first, which is the
/// order they are looked at in. While a panel is open they are only those that name `panel` in their condition: so no
/// key that a mapping has for the code does anything to it.
pub fn active_layers<'m>(mapping: &'m Mapping, context: &Context) -> Vec<&'m Layer> {
    let layers = layers_that_hold(mapping, context).into_iter();
    layers
        .filter(|layer| !context.has_a_panel() || names_the_panel(layer))
        .collect()
}

/// Whether a layer of `mapping` can be in force while the `panel` is open, which is `review` or `tree`. With none no key
/// does anything there, and the panel could not be closed. A layer with `panel == closed` is not one.
pub(crate) fn has_a_layer_for_the_panel(mapping: &Mapping, panel: &str) -> bool {
    let of_the_panel = |test: &&Test| test.context == PANEL;
    let is_for_the_open_one = |layer: &Layer| {
        let mut tests = layer.when.tests().iter().filter(of_the_panel);
        names_the_panel(layer) && tests.all(|test| test.holds_for(Some(panel)))
    };
    mapping.layers().iter().any(is_for_the_open_one)
}

fn names_the_panel(layer: &Layer) -> bool {
    let mut tests = layer.when.tests().iter();
    tests.any(|test| test.context == PANEL)
}

/// The layers of `mapping` whose conditions hold in `context`, the later first, whether a panel is open or not: the
/// cursor and the selection behind it are as they were.
pub fn layers_that_hold<'m>(mapping: &'m Mapping, context: &Context) -> Vec<&'m Layer> {
    mapping
        .layers()
        .iter()
        .rev()
        .filter(|layer| layer.when.holds(&|name| context.value(name)))
        .collect()
}

/// `sequence` as a mapping spells it, with a space between two keys: `g g`, `f <character>`.
pub fn spelling_of(sequence: &[Press]) -> String {
    let spellings: Vec<String> = sequence.iter().map(Press::to_string).collect();
    spellings.join(" ")
}

/// What a sequence of keys has found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    /// These actions, of which the first can run, and the character that `<character>` took, for
    /// the actions that want one.
    Run(&'a [Action], Option<char>),
    /// A longer sequence starts like this one: the next key decides.
    Prefix,
    /// The sequence is not bound.
    Nothing,
}

/// Looks `sequence` up in `layers`, which are the active ones, the later first. The first layer
/// that has an answer gives it:
///
/// 1. It binds the whole sequence to actions of which the first can run: they are run.
/// 2. The sequence starts a longer binding of it: the next key is waited for.
/// 3. It binds the sequence to `false`: the search stops, as for no binding.
/// 4. It binds it to an action that cannot run now: the layer is passed over.
/// 5. No layer has an answer: [`Found::Nothing`], and [`default_action`] says what happens.
///
/// With `g g` in the later layer and `g` in the lower one, `g` waits. With `j` bound to
/// `prompt_accept` in the later layer while the prompt is closed, `j` is what the lower one says.
pub fn look_up<'a>(
    layers: &[&'a Layer],
    sequence: &[Press],
    can_run: &dyn Fn(&Action) -> bool,
) -> Found<'a> {
    layers
        .iter()
        .find_map(|layer| answer_of(layer, sequence, can_run))
        .unwrap_or(Found::Nothing)
}

/// The action for a sequence that no layer binds, where characters are typed into something: the
/// prompt, or the text where a layer says so. A first key that typed a character is
/// `insert_text` with it, and anything else is `cancel`. So `x` is `insert_text x`, while `escape`,
/// and the `x` of a `g x` that leads nowhere, are `cancel`.
pub fn default_action(sequence: &[Press]) -> Action {
    match sequence {
        [only] => only.typed().map_or(Action::Cancel, |typed| {
            Action::InsertText(Some(typed.to_string()))
        }),
        _ => Action::Cancel,
    }
}

/// `actions` with `character` given to each that wants one: `move to_character` with `t` is
/// `move to_character t`. With no character they are as they were.
pub fn with_character(actions: &[Action], character: Option<char>) -> Vec<Action> {
    actions
        .iter()
        .cloned()
        .map(|action| match character {
            Some(character) => action.given(character),
            None => action,
        })
        .collect()
}

/// What one layer says of `sequence`, or `None` when it is passed over.
fn answer_of<'a>(
    layer: &'a Layer,
    sequence: &[Press],
    can_run: &dyn Fn(&Action) -> bool,
) -> Option<Found<'a>> {
    let whole = bindings_of_the_whole(layer, sequence);
    let that_runs = whole
        .iter()
        .map_while(|binding| actions_of(binding, sequence))
        .find(|actions| actions.can_run(can_run));
    if let Some(GivenActions { actions, character }) = that_runs {
        return Some(Found::Run(actions, character));
    }
    if starts_a_longer_one(layer, sequence) {
        return Some(Found::Prefix);
    }
    whole
        .iter()
        .any(|binding| binding.bound == Bound::Nothing)
        .then_some(Found::Nothing)
}

/// The layer's bindings of the whole `sequence`. One that names every key comes before one that
/// ends in `<character>`: `f a` before `f <character>`.
fn bindings_of_the_whole<'a>(layer: &'a Layer, sequence: &[Press]) -> Vec<&'a Binding> {
    let (any_character, every_key_named): (Vec<_>, Vec<_>) = layer
        .bindings
        .iter()
        .filter(|binding| {
            binding.sequence.len() == sequence.len() && begins_with(binding, sequence)
        })
        .partition(|binding| ends_in_any_character(binding));
    [every_key_named, any_character].concat()
}

fn starts_a_longer_one(layer: &Layer, sequence: &[Press]) -> bool {
    layer
        .bindings
        .iter()
        .any(|binding| binding.sequence.len() > sequence.len() && begins_with(binding, sequence))
}

/// Whether each thing pressed matches the binding's step in its place. The binding is no shorter
/// than `sequence`.
pub(crate) fn begins_with(binding: &Binding, sequence: &[Press]) -> bool {
    binding
        .sequence
        .iter()
        .zip(sequence)
        .all(|(step, pressed)| pressed.matches(step))
}

fn ends_in_any_character(binding: &Binding) -> bool {
    binding.sequence.last() == Some(&Step::AnyCharacter)
}

/// The actions of a binding, with the character its `<character>` took.
struct GivenActions<'a> {
    actions: &'a [Action],
    character: Option<char>,
}

impl GivenActions<'_> {
    /// Whether the first can run, once it has its character. The others are tried when their turn
    /// comes.
    fn can_run(&self, can_run: &dyn Fn(&Action) -> bool) -> bool {
        with_character(self.actions, self.character)
            .first()
            .is_some_and(can_run)
    }
}

/// The actions `binding` gives for `sequence`, or `None` when it is bound to `false`.
fn actions_of<'a>(binding: &'a Binding, sequence: &[Press]) -> Option<GivenActions<'a>> {
    let Bound::Actions(actions) = &binding.bound else {
        return None;
    };
    let character = sequence
        .last()
        .filter(|_| ends_in_any_character(binding))
        .and_then(Press::typed);
    Some(GivenActions { actions, character })
}
