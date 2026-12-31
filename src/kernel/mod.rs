//! The kernel: the vocabulary every feature speaks, as plain types and pure functions.
//!
//! It holds:
//! - text (`text`): a file's bytes, with an edit that gives a new text, and a version that is the
//!   hash of the whole text;
//! - edits and changes (`edit`): what happened to a text, each edit marked exact, moved or
//!   guessed;
//! - kept bytes (`kept`): which bytes of the old text are still in the new one, and where, so a
//!   cursor can be moved through a change;
//! - diff (`diff`): the change between two texts, when nobody saw it happen;
//! - the syntax tree (`tree`): the nodes of a parsed file, each with a hash of its text;
//! - node ids (`node_id`): the name of a node in one version of a file;
//! - carry (`carry`): which node of an old tree is which node of a new one;
//! - a text that is looked for (`sought`): where it is in another text, in any case or in its own;
//! - the mark of a line of the notes (`note_line`): a question or a task, and where it stands.
//!
//! Everything here is deterministic and fast. The same input always gives the same output: no
//! files, no processes, no network, no clock, no randomness and no ports. An id is worked out
//! from what it names, never generated. The kernel uses nothing else in the crate, so every
//! feature can use it and it can be tested with plain values.
//!
//! Each function has a time budget, held by `cargo bench` (`benches/kernel.rs`). See the design in
//! `docs/superpowers/specs/2026-12-23-kernel-design.md` and the measurements in
//! `docs/measurements/`.

// spellbook:region kernel-files (from src/kernel/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod carry;
pub mod compared_lines;
pub mod diff;
pub mod edit;
pub mod hash;
pub mod hex_start;
pub mod kept;
pub mod node_id;
pub mod note_line;
pub mod sought;
pub mod text;
pub mod tree;
// spellbook:end kernel-files
