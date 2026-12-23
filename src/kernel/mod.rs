//! The kernel: the vocabulary every feature speaks. It will hold text, the syntax tree, node ids
//! and edits, as plain types and pure functions.
//!
//! Everything here is deterministic and fast. The same input always gives the same output: no
//! files, no processes, no network, no clock, no randomness and no ports. An id is worked out
//! from what it names, never generated. The kernel uses nothing else in the crate, so every
//! feature can use it and it can be tested with plain values.
//!
//! Nothing is here yet: it is the next step of the build.

// spellbook:region kernel-files (from src/kernel/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod carry;
pub mod diff;
pub mod edit;
pub mod hash;
pub mod kept;
pub mod node_id;
pub mod text;
pub mod tree;
// spellbook:end kernel-files
