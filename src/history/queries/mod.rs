//! The queries of the history feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/history/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod is_it_kept;
pub mod is_never_kept;
pub mod place_now;
pub mod that_may_be_shown;
pub mod version_lines;
pub mod versions_at;
// spellbook:end files-of-a-folder
