//! The adapters of the review feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/review/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod in_memory_review_store;
pub mod json_review_store;
// spellbook:end files-of-a-folder
