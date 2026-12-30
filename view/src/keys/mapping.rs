//! A mapping as a value: the contexts it declares, its layers of bindings, and short names.

use std::collections::BTreeMap;

use crate::actions::action::Action;
use crate::frame::CursorShape;
use crate::keys::condition::Condition;
use crate::keys::key::Key;

/// A context the mapping declares, with its values. The first value is where it starts.
///
/// `pane` with the values `left` and `right` starts as `left`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredContext {
    pub name: String,
    pub values: Vec<String>,
}

/// One key of a sequence, or the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Key(Key),
    /// `<character>`: any typed character, given to the action as its argument.
    AnyCharacter,
    Click,
    Drag,
    Wheel,
}

/// What a sequence is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// One action, or a list run in order.
    Actions(Vec<Action>),
    /// `false`: the sequence is not bound, whatever a lower layer says.
    Nothing,
}

/// A sequence of keys and what it is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub sequence: Vec<Step>,
    pub bound: Bound,
    /// What the list of keys says it does, such as `find a definition`. Without one the list has the text of the
    /// actions.
    pub name: Option<String>,
}

/// Where the head may rest. The first value is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rests {
    #[default]
    Anywhere,
    OnACharacter,
}

/// What a selection covers. The first value is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Covers {
    #[default]
    Between,
    WithItsEnds,
    WholeLines,
}

/// Whether `move` leaves an empty selection or extends. The first value is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moves {
    #[default]
    Collapses,
    KeepsTheAnchor,
}

/// Where a typed character goes that no layer binds, while the prompt is closed. The first value is
/// the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Typed {
    #[default]
    Nowhere,
    IntoTheText,
}

/// The settings a layer gives. `None` leaves the setting to a lower layer, and the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub cursor: Option<CursorShape>,
    pub rests: Option<Rests>,
    pub selection: Option<Covers>,
    pub moves: Option<Moves>,
    pub typed: Option<Typed>,
}

/// Bindings and settings that apply while the condition holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub when: Condition,
    pub settings: Settings,
    /// In the order of the file.
    pub bindings: Vec<Binding>,
}

/// What a file gives a mapping itself, before its parent's parts are put in front.
pub(crate) struct OwnParts {
    pub(crate) contexts: Vec<DeclaredContext>,
    pub(crate) names: BTreeMap<String, String>,
    pub(crate) layers: Vec<Layer>,
}

/// A mapping: its name, the contexts it declares (the parent's first), the short names the prompt
/// knows, and its layers (the parent's first, so its own win).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    name: String,
    contexts: Vec<DeclaredContext>,
    names: BTreeMap<String, String>,
    layers: Vec<Layer>,
}

impl Mapping {
    /// The mapping `name` with its own contexts, short names and layers added after the parent's.
    /// A short name of its own replaces the parent's of the same word.
    pub(crate) fn new(parent: Option<Mapping>, name: String, own: OwnParts) -> Mapping {
        let parent = parent.unwrap_or_else(|| Mapping {
            name: String::new(),
            contexts: Vec::new(),
            names: BTreeMap::new(),
            layers: Vec::new(),
        });
        Mapping {
            name,
            contexts: [parent.contexts, own.contexts].concat(),
            names: parent.names.into_iter().chain(own.names).collect(),
            layers: [parent.layers, own.layers].concat(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The contexts it declares, its parent's first. The editor's own are not among them.
    pub fn contexts(&self) -> &[DeclaredContext] {
        &self.contexts
    }

    /// The layers, the parent's first: a later layer wins over an earlier one.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The action text a short name stands for: with `names.q = "quit"`, `short_name("q")` is
    /// `Some("quit")`.
    pub fn short_name(&self, name: &str) -> Option<&str> {
        self.names.get(name).map(String::as_str)
    }
}
