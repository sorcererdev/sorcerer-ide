// spellbook:region view-top-level-files (from view/src/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod changes;
pub mod composition;
pub mod context;
pub mod copy;
pub mod effect;
pub mod exchange;
pub mod frame;
pub mod input;
pub mod layout;
pub mod opening;
pub mod out_of_date;
pub mod pointed;
pub mod prompt;
pub mod register;
pub mod scroll;
pub mod shown_document;
pub mod waiting;
// spellbook:end view-top-level-files
// spellbook:region view-top-level-folders (from view/src/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod actions;
pub mod colour;
pub mod keys;
pub mod link;
pub mod selections;
pub mod view;
// spellbook:end view-top-level-folders
pub use sorcerer_ide;
