//! The queries of the history feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/history/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod is_it_kept;
// spellbook:end files-of-a-folder
