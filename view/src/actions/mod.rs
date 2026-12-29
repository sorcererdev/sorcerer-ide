//! Actions: what the editor can be asked to do, as values with a text form, and the registry.
// spellbook:region view-files-of-a-folder (from view/src/actions/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod action;
pub mod edits;
pub mod in_the_file;
pub mod last_line;
pub mod lists_in_flight;
pub mod operators;
pub mod over_blocks;
pub mod pasting;
pub mod registry;
pub mod row;
pub mod run;
pub mod shifting;
pub mod typing;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/actions/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder
