//! The commands of the notes feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/notes/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod ask_from_code;
pub mod give_at_code;
pub mod give_block;
pub mod give_line;
pub mod make_here;
pub mod open_blocks;
pub mod open_notes;
pub mod write_answers;
pub mod write_ends;
// spellbook:end files-of-a-folder
