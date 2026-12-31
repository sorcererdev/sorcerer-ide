//! The commands of the history feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/history/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod bring_back;
pub mod end_recording;
pub mod end_the_round;
pub mod follow_changes;
pub mod note_the_held_files;
pub mod record_the_next;
pub mod wait_for_a_change;
// spellbook:end files-of-a-folder
