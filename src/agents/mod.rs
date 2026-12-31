//! The agents feature: the sessions connected now, what each may call, and the programs that the core starts for them.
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
pub use internals::domain::program_said::{
    Heard, ProgramEnd, ProgramSaid, StopHow, ToolCalled, WhyFailed,
};
pub use internals::domain::program_start::{ConversationId, NotStarted};
pub use internals::domain::session::SessionNow;
pub use internals::domain::ticket::Ticket;
pub use internals::domain::who_it_is::WhoItIs;
