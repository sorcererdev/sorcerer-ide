//! The adapters of the history feature: the real implementation of each port and
//! its in-memory double. Only the feature's `main.rs` names them.

// spellbook:region files-of-a-folder (from src/history/internals/adapters/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod git_person;
pub mod histories_folder;
pub mod in_memory_reading;
pub mod in_memory_versions;
pub mod leyline_names;
pub mod leyline_reading;
pub mod leyline_versions;
pub mod person_of_a_test;
pub mod record_opening;
// spellbook:end files-of-a-folder
