//! The adapters of the protocol feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/protocol/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod in_memory_link;
pub mod message_queue;
pub mod socket_link;
pub mod watchers;
// spellbook:end files-of-a-folder
