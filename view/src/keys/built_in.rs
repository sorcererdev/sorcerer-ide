//! The mapping the view starts with, which is the file `vim.toml`, and the contexts the editor
//! has of its own.

use crate::keys::mapping::{DeclaredContext, Mapping};
use crate::keys::read_mapping::read_mapping;

const VIM: &str = include_str!("vim.toml");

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
