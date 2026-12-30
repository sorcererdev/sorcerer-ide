//! The link to the core: the only part of the view that does I/O. It finds the core, carries
//! requests to it and replies back, and settles a view by that exchange.
// spellbook:region view-files-of-a-folder (from view/src/link/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod asked_on_a_thread;
pub mod core_link;
pub mod find_core;
pub mod in_process_core;
pub mod in_process_core_link;
pub mod own_mapping;
pub mod reading;
pub mod settle;
pub mod socket_core_link;
pub mod time_zone;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/link/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder
