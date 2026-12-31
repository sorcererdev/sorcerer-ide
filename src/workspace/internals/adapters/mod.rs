//! The adapters of the workspace feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/workspace/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod counting_parser;
pub mod disk_files;
pub mod git_rules;
pub mod in_memory_files;
pub mod language;
pub mod noted_disk_changes;
pub mod persons_ignore_file;
pub mod queued_announcements;
pub mod repository_root;
pub mod tidy_spans;
pub mod tree_sitter_parser;
pub mod watched_folder;
pub mod yaml_guard;
pub mod yaml_kept_lines;
// spellbook:end files-of-a-folder
