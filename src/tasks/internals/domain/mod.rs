//! The domain of the tasks feature: its own types and pure functions. It uses
//! the kernel and the standard library only, and does no I/O.

// spellbook:region files-of-a-folder (from src/tasks/internals/domain/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod asked;
pub mod held_tasks;
pub mod instruction;
pub mod pace;
pub mod refusal;
pub mod saying;
pub mod shared_tasks;
pub mod task;
// spellbook:end files-of-a-folder
