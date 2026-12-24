//! The commands of the tool server feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/tool_server/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod answer_message;
pub mod call_tool;
// spellbook:end files-of-a-folder
