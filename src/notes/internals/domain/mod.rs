//! The domain of the notes feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/notes/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod block_files;
pub mod list;
pub mod marked_line;
pub mod notes_now;
pub mod old_notes;
pub mod places;
pub mod refusal;
pub mod told;
// spellbook:end files-of-a-folder
