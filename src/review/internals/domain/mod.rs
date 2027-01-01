//! The domain of the review feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and the vocabulary a lower feature re-exports
//! (`workspace`'s `Author`, `ChangeMade`, `ChangeNumber`, `FilePath`, `KEPT_CHANGES`, `LastChange` and
//! `SessionNumber`), and does no I/O.

// spellbook:region files-of-a-folder (from src/review/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod agent;
pub mod changed_by;
pub mod file_hunks;
pub mod file_mark;
pub mod held_review;
pub mod hunk;
pub mod kept_review;
pub mod line_edit;
pub mod moved_lines;
pub mod refusal;
pub mod rejection;
pub mod row;
pub mod store_lock;
pub mod taken;
// spellbook:end files-of-a-folder
