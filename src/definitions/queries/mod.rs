//! The queries of the definitions feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/definitions/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod definitions_as_read;
pub mod find;
// spellbook:end files-of-a-folder
