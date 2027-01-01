//! The queries of the review feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/review/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod changed_by;
pub mod hunks_of_file;
pub mod lines_to_review;
pub mod to_review;
// spellbook:end files-of-a-folder
