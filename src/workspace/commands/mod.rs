//! The commands of the workspace feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/workspace/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod bring_file_back;
pub mod close_workspace;
pub mod create_file;
pub mod delete_file;
pub mod delete_node;
pub mod discard_edits;
pub mod edit_text;
pub mod hold_file;
pub mod insert_node;
pub mod look_again;
pub mod open_lines;
pub mod open_marked;
pub mod open_whole_file;
pub mod rename_file;
pub mod replace_node;
pub mod save_file;
pub mod settle;
pub mod take_back;
pub mod take_in_from_disk;
pub mod wait_for_a_new_look;
// spellbook:end files-of-a-folder
