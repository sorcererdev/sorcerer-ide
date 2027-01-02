//! The domain of the documents feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/documents/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod adding;
pub mod block;
pub mod block_change;
pub mod block_text_edit;
pub mod blocks_turned;
pub mod brought;
pub mod closing;
pub mod cursors;
pub mod document;
pub mod document_event;
pub mod document_name;
pub mod edits_in_the_files;
pub mod exchanges;
pub mod finding;
pub mod followed;
pub mod found_again;
pub mod groups;
pub mod held_documents;
pub mod kept_as_it_is;
pub mod kept_document;
pub mod kept_lines;
pub mod list_number;
pub mod moving;
pub mod offers;
pub mod own_changes;
pub mod passed;
pub mod refusal;
pub mod role;
pub mod store_lock;
pub mod stretch;
// spellbook:end files-of-a-folder
