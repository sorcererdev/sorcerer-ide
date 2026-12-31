//! The domain of the agents feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and the vocabulary a lower feature re-exports
//! (`workspace`'s `SessionNumber`), and does no I/O.

// spellbook:region files-of-a-folder (from src/agents/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod client;
pub mod connected_sessions;
pub mod expected_sessions;
pub mod grant;
pub mod program_said;
pub mod program_start;
pub mod session;
pub mod ticket;
pub mod who_it_is;
// spellbook:end files-of-a-folder
