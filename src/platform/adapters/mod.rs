//! The adapters of the project-wide ports: the real ones the running core uses, and the doubles
//! tests use. Only a `main.rs` names them.

// spellbook:region files-of-a-folder (from src/platform/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod fixed_clock;
pub mod refused_core_sockets;
pub mod system_clock;
pub mod unix_core_sockets;
// spellbook:end files-of-a-folder
