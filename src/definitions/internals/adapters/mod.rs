//! The adapters of the definitions feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/definitions/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod in_memory_workers;
pub mod thread_workers;
// spellbook:end files-of-a-folder
