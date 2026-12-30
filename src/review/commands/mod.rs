//! The commands of the review feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/review/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod accept;
pub mod follow_changes;
pub mod keep_review;
pub mod reject;
pub mod restore_review;
// spellbook:end files-of-a-folder
