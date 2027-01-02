//! The queries of the agents feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/agents/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod may_call;
pub mod name_of_session;
pub mod session_of_ticket;
pub mod sessions;
pub mod was_started_here;
pub mod who_is_session;
// spellbook:end files-of-a-folder
