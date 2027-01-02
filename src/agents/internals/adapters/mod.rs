//! The adapters of the agents feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/agents/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod claude_call;
pub mod claude_command;
pub mod claude_output;
pub mod claude_program;
pub mod in_memory_agent_programs;
pub mod refused_agent_programs;
// spellbook:end files-of-a-folder
