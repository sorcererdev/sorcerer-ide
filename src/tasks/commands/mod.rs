//! The commands of the tasks feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/tasks/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod changes_were_followed;
pub mod end_news;
pub mod forget_task;
pub mod give_task;
pub mod note_the_ends;
pub mod say_its_block;
pub mod stop_every_task;
pub mod stop_task;
pub mod take_the_end;
pub mod wait_for_news;
// spellbook:end files-of-a-folder
