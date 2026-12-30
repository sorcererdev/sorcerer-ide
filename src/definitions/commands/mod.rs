//! The commands of the definitions feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/definitions/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod ask_for_a_reading;
pub mod end_readings;
pub mod read_the_repository;
pub mod wait_for_a_new_reading;
pub mod wait_for_a_reading;
// spellbook:end files-of-a-folder
