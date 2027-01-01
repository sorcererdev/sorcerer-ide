//! The queries of the documents feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/documents/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod bytes_in_file;
pub mod caught_up;
pub mod definition_in_block;
pub mod document_text;
pub mod every_block;
pub mod every_text;
pub mod had_a_block;
pub mod nodes_to_add;
pub mod place_in_block;
// spellbook:end files-of-a-folder
