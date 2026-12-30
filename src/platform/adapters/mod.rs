//! The adapters of the project-wide ports: the real ones the running core uses, and the doubles
//! tests use. Only a `main.rs` names them.

// spellbook:region files-of-a-folder (from src/platform/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod counted_random_bytes;
pub mod fixed_clock;
pub mod git_folder;
pub mod refused_core_sockets;
pub mod store_file;
pub mod system_clock;
pub mod system_random_bytes;
pub mod unix_core_sockets;
// spellbook:end files-of-a-folder
