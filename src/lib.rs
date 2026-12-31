//! The Sorcerer IDE core as a library: the program in `main.rs` and the service-level tests in
//! `tests/` reach every feature through it.
//!
//! This file holds module declarations only. `spellbook sync` keeps the list: create a module's
//! folder (the `feature` generator does) and run it, rather than typing the line.

// spellbook:region top-level-modules (from src/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod agents;
pub mod cli;
pub mod definitions;
pub mod documents;
pub mod history;
pub mod kernel;
pub mod notes;
pub mod platform;
pub mod protocol;
pub mod review;
pub mod tasks;
pub mod tool_server;
pub mod workspace;
// spellbook:end top-level-modules
