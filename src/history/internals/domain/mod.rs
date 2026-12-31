//! The domain of the history feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/history/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod change_to_keep;
pub mod draft;
pub mod history_refusal;
pub mod kept_version;
pub mod left_out;
pub mod line;
pub mod lines_counted;
pub mod named_parts;
pub mod not_kept;
pub mod shared_line;
pub mod text_that_came_back;
// spellbook:end files-of-a-folder
