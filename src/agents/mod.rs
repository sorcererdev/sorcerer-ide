//! The agents feature: the sessions connected now, and what each may call.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::client::Client;
pub use internals::domain::connected_sessions::Claimed;
pub use internals::domain::grant::{Grant, Permission};
pub use internals::domain::session::SessionNow;
pub use internals::domain::ticket::Ticket;
