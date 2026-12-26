//! The mapping the view starts with, which is the file `vim.toml`, and the contexts the editor
//! has of its own.

use crate::actions::action::{Action, Target};
use crate::keys::key::Key;
use crate::keys::mapping::{Bound, DeclaredContext, Mapping, Step};
use crate::keys::read_mapping::read_mapping;

const VIM: &str = include_str!("vim.toml");

/// A move of the cursor by one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMove {
    Down,
    Up,
}

/// The mapping built into the program of that name, or `None`. Only `vim` is.
pub fn built_in(name: &str) -> Option<Mapping> {
    (name == "vim")
        .then(|| read_mapping(VIM, &|_| None).expect("the built-in mapping is checked by a test"))
}

/// The mapping the window starts with.
pub fn default_mapping() -> Mapping {
    built_in("vim").expect("the built-in mapping is there")
}

/// The contexts the editor has of its own, which every mapping may test: `waiting`, `count` and
/// `prompt`, each with its first value as the start.
pub fn editor_contexts() -> Vec<DeclaredContext> {
    [
        ("waiting", ["nothing", "operator"]),
        ("count", ["none", "begun"]),
        ("prompt", ["closed", "open"]),
    ]
    .map(|(name, values)| DeclaredContext {
        name: name.to_string(),
        values: values.map(str::to_string).to_vec(),
    })
    .to_vec()
}

/// The move `key` is bound to by a layer of the starting mapping: down or up, and `None` for any
/// other key. Only a one-key binding is looked at until the lookup of a sequence is built.
pub fn bound_to(key: &Key) -> Option<LineMove> {
    default_mapping()
        .layers()
        .iter()
        .flat_map(|layer| &layer.bindings)
        .find_map(
            |binding| match (binding.sequence.as_slice(), &binding.bound) {
                ([Step::Key(bound)], Bound::Actions(actions)) if bound == key => {
                    line_move_of(actions)
                }
                _ => None,
            },
        )
}

fn line_move_of(actions: &[Action]) -> Option<LineMove> {
    match actions {
        [Action::Move(Target::Down)] => Some(LineMove::Down),
        [Action::Move(Target::Up)] => Some(LineMove::Up),
        _ => None,
    }
}
