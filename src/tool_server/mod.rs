//! The tool server feature: the agent's way in: each tool mapped to one command or query of the workspace.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod messages;
pub mod queries;

pub use internals::domain::link_error::{BridgeEnd, ToolsLinkError};
pub use internals::domain::tool::Tool;
