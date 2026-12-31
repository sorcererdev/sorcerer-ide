//! The ports of the history feature: traits for what its commands and queries need
//! from outside, speaking only in domain and kernel types.

// spellbook:region files-of-a-folder (from src/history/internals/ports/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod committing_person;
pub mod definition_names;
pub mod kept_versions;
pub mod version_store;
// spellbook:end files-of-a-folder
