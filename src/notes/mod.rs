//! The notes feature: the person's notes, one file in which a line can be given to an agent.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;
pub use internals::domain::list::ToMake;
pub use internals::domain::refusal::NotesRefusal;
