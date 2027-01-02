//! The commands of the notes feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/notes/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod ask_from_code;
pub mod give_block;
pub mod make_here;
pub mod open_blocks;
pub mod put_code;
pub mod save_notes;
pub mod show_offered_here;
pub mod write_answers;
// spellbook:end files-of-a-folder
