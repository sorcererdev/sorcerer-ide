//! The domain of the documents feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/documents/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod block;
pub mod document;
pub mod document_name;
pub mod held_documents;
pub mod refusal;
// spellbook:end files-of-a-folder
