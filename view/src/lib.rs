// spellbook:region view-top-level-files (from view/src/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod context;
pub mod copy;
pub mod frame;
pub mod input;
pub mod layout;
pub mod opening;
pub mod scroll;
pub mod view;
// spellbook:end view-top-level-files
// spellbook:region view-top-level-folders (from view/src/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod actions;
pub mod colour;
pub mod keys;
pub mod link;
pub mod selections;
// spellbook:end view-top-level-folders
pub use sorcerer_ide;
