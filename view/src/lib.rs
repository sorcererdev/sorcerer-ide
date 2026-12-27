// spellbook:region view-top-level-files (from view/src/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod context;
pub mod copy;
pub mod effect;
pub mod frame;
pub mod input;
pub mod layout;
pub mod opening;
pub mod pointed;
pub mod prompt;
pub mod read_again;
pub mod register;
pub mod scroll;
pub mod shown_document;
pub mod view;
pub mod waiting;
// spellbook:end view-top-level-files
// spellbook:region view-top-level-folders (from view/src/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod actions;
pub mod colour;
pub mod keys;
pub mod link;
pub mod selections;
// spellbook:end view-top-level-folders
pub use sorcerer_ide;
