//! The mapping the view starts with, which is the file `vim.toml`, and the contexts the editor
//! has of its own.

use crate::actions::action::OperatorName;

use crate::buffers::Buffer;
use crate::keys::mapping::{DeclaredContext, Mapping};
use crate::keys::read_mapping::read_mapping;

const VIM: &str = include_str!("vim.toml");

/// The context that says which panel is open, over the document or beside it, and its value while there is none.
pub(crate) const PANEL: &str = "panel";
pub(crate) const NO_PANEL: &str = "closed";
/// Its value while the panel of what agents changed is open.
pub(crate) const REVIEW_PANEL: &str = "review";
/// Its value while the tree of the files is open.
pub(crate) const TREE_PANEL: &str = "tree";
/// Its value while the versions of a definition are.
pub(crate) const HISTORY_PANEL: &str = "history";
/// The context that says which buffer the view is of: the code or the notes.
pub(crate) const BUFFER: &str = "buffer";
/// The context that says whether the text that the cursor is in can be changed, or is kept as it is.
pub(crate) const TEXT: &str = "text";
pub(crate) const TO_CHANGE: &str = "to_change";
pub(crate) const TO_READ: &str = "to_read";
/// Its value in a block that can be changed once it is open: it is closed to its header, and shows no text.
pub(crate) const CLOSED_TEXT: &str = "closed";

/// The mapping built into the program of that name, or `None`. Only `vim` is.
pub fn built_in(name: &str) -> Option<Mapping> {
    (name == "vim")
        .then(|| read_mapping(VIM, &|_| None).expect("the built-in mapping is checked by a test"))
}

/// The mapping the window starts with.
pub fn default_mapping() -> Mapping {
    built_in("vim").expect("the built-in mapping is there")
}

/// The contexts the editor has of its own, which every mapping may test: `waiting`, `count`,
/// `register`, `prompt`, `list`, `panel` and `buffer`, each with its first value as the start.
pub fn editor_contexts() -> Vec<DeclaredContext> {
    let what_waits = std::iter::once("nothing").chain(OperatorName::words());
    let buffers = [Buffer::Code, Buffer::Notes].map(Buffer::name);
    let panels = [NO_PANEL, REVIEW_PANEL, TREE_PANEL, HISTORY_PANEL];
    vec![
        declared("waiting", what_waits),
        declared("count", ["none", "begun"].into_iter()),
        declared("register", ["none", "named"].into_iter()),
        declared("prompt", ["closed", "open", "question"].into_iter()),
        declared("list", ["closed", "open"].into_iter()),
        declared(PANEL, panels.into_iter()),
        declared(BUFFER, buffers.into_iter()),
        declared(TEXT, [TO_CHANGE, TO_READ, CLOSED_TEXT].into_iter()),
    ]
}

fn declared(name: &str, values: impl Iterator<Item = &'static str>) -> DeclaredContext {
    DeclaredContext {
        name: name.to_string(),
        values: values.map(str::to_string).collect(),
    }
}
