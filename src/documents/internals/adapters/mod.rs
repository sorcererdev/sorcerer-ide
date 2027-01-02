//! The adapters of the documents feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/documents/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod in_memory_document_store;
pub mod json_document_store;
pub mod json_offered;
pub mod json_role;
pub mod old_depths;
// spellbook:end files-of-a-folder
