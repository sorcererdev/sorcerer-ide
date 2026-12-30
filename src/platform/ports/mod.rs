//! The project-wide ports: traits that commands and queries depend on, in place of the thing
//! itself.

// spellbook:region files-of-a-folder (from src/platform/ports/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod clock;
pub mod core_sockets;
pub mod random_bytes;
// spellbook:end files-of-a-folder
