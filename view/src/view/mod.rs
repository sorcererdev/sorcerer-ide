//! The view: a value that takes input and says what to send to the core. It has no thread and does
//! no I/O; the link carries what it asks.
// spellbook:region view-files-of-a-folder (from view/src/view/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod browsing;
pub mod composing;
pub mod deciding_here;
pub mod deleting;
pub mod finding;
pub mod for_actions;
pub mod from_core;
pub mod given_indents;
pub mod giving_a_task;
pub mod going_over;
pub mod kept_as_it_is;
pub mod listing_lines;
pub mod making_a_file;
pub mod not_told_yet;
pub mod noting;
pub mod operators;
pub mod panels;
pub mod past;
pub mod pasting;
pub mod reviewing;
pub mod said_of_agents;
pub mod searching;
pub mod starting;
pub mod taken_out;
pub mod the_view;
pub mod waiting_for_the_core;
pub mod whole_file;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/view/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder

pub use the_view::View;
