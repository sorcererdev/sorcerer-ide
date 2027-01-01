//! The queries of the workspace feature. A query changes nothing and never calls a
//! command, so it can run while a command is running.

// spellbook:region files-of-a-folder (from src/workspace/queries/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod by_the_rules_of_git;
pub mod changes_after;
pub mod definition_at;
pub mod definitions_holding;
pub mod definitions_in;
pub mod deletion_of;
pub mod events_announced;
pub mod every_file;
pub mod file_after;
pub mod file_mark;
pub mod file_now;
pub mod file_settled;
pub mod file_text;
pub mod file_to_git;
pub mod files;
pub mod files_asked;
pub mod folder;
pub mod held_files;
pub mod held_unsaved;
pub mod marked_file;
pub mod nodes;
pub mod nodes_of_whole_lines;
pub mod read_node;
pub mod still_as_read;
pub mod text_and_changes;
pub mod text_and_definitions;
pub mod unsaved_files;
pub mod whole_lines;
// spellbook:end files-of-a-folder
