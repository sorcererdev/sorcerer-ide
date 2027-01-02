//! The commands of the documents feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/documents/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod add_block;
pub mod add_blocks;
pub mod catch_up;
pub mod close_block;
pub mod close_window;
pub mod delete_definition;
pub mod end_told;
pub mod find_again;
pub mod follow_changes;
pub mod keep_documents;
pub mod lay_out_blocks;
pub mod make_block;
pub mod move_block;
pub mod note_cursor;
pub mod offer_blocks;
pub mod open_document;
pub mod open_window;
pub mod redo;
pub mod remove_all_blocks;
pub mod remove_block;
pub mod remove_blocks;
pub mod restore_documents;
pub mod save_document;
pub mod set_role;
pub mod show_code_of;
pub mod show_offered;
pub mod shrink_block;
pub mod take_offered;
pub mod tell;
pub mod type_in_blocks;
pub mod type_in_files;
pub mod undo;
pub mod wait_for_told;
// spellbook:end files-of-a-folder
