//! The domain of the tool server feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/tool_server/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod link_error;
pub mod session_line;
pub mod tool;
// spellbook:end files-of-a-folder
