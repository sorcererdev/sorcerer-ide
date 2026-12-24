//! The protocol feature: the messages a window or the command line sends, each mapped to one command or query of the workspace.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them.

pub mod commands;
mod internals;
pub mod main;
pub mod messages;
pub mod queries;
