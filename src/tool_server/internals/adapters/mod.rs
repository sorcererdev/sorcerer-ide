//! The adapters of the tool server feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/tool_server/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod in_memory_parent_program;
pub mod in_memory_session_link;
pub mod parent_process;
pub mod socket_session_link;
// spellbook:end files-of-a-folder
