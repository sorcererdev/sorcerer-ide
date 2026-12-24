//! The queries of the workspace feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/workspace/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod file_after;
pub mod file_now;
pub mod nodes;
pub mod read_node;
pub mod unsaved_files;
// spellbook:end files-of-a-folder
