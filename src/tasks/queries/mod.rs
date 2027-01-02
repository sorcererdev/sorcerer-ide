//! The queries of the tasks feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/tasks/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod news_due;
pub mod tasks_now;
// spellbook:end files-of-a-folder
