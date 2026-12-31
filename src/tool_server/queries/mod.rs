//! The queries of the tool server feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/tool_server/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod buffer_text;
pub mod claim_line;
pub mod tool_text;
pub mod tools_of_session;
// spellbook:end files-of-a-folder
