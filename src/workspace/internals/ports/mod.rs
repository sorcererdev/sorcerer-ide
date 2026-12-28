//! The ports of the workspace feature: traits for what its commands and queries need
//! from outside, speaking only in domain and kernel types.

// spellbook:region files-of-a-folder (from src/workspace/internals/ports/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod announcements;
pub mod disk_changes;
pub mod files;
pub mod parser;
// spellbook:end files-of-a-folder
