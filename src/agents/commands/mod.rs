//! The commands of the agents feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/agents/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod claim_session;
pub mod close_session;
pub mod expect_no_more;
pub mod expect_session;
pub mod name_client;
pub mod open_session;
pub mod start_program;
pub mod stop_program;
// spellbook:end files-of-a-folder
