//! The domain of the agents feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/agents/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod client;
pub mod connected_sessions;
pub mod grant;
pub mod session;
// spellbook:end files-of-a-folder
