//! The domain of the workspace feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/workspace/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod author;
pub mod changes;
pub mod definition;
pub mod deletion;
pub mod disk_stamp;
pub mod edited_place;
pub mod events_announced;
pub mod file_in_nodes;
pub mod file_mark;
pub mod file_path;
pub mod file_text;
pub mod finding;
pub mod folder;
pub mod held_node;
pub mod hinted;
pub mod insertion;
pub mod landing;
pub mod last_seen;
pub mod line_edit;
pub mod line_facts;
pub mod listed_definition;
pub mod node_line;
pub mod node_mark;
pub mod node_now;
pub mod open_file;
pub mod open_files;
pub mod outcome;
pub mod refusal;
pub mod spacing;
pub mod steps;
pub mod taking_back;
pub mod text_edit;
pub mod unit;
pub mod value_beside;
pub mod ways;
pub mod where_now;
pub mod whereabouts;
pub mod whole_lines;
// spellbook:end files-of-a-folder
