//! What the whole project shares: ports for common utilities, such as the clock, each with its
//! real adapter and a test double.
//!
//! Any command or query may depend on a port here, and a feature's `main.rs` injects the adapter
//! like any other. Later this is also where the one database connection and the one way of
//! reading and writing Git live, for the adapters inside features to use. The kernel never uses
//! anything here: it stays pure.

// spellbook:region platform-parts (from src/platform/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod adapters;
pub mod ports;
// spellbook:end platform-parts
