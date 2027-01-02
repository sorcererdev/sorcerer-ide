//! The tasks feature: the tasks that a person gave to agents while this core runs.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::asked::{Asked, ToolsOfTasks};
pub use internals::domain::refusal::TasksRefusal;
pub use internals::domain::task::{Changes, Doing, Noted, State, Task, TaskNumber, Why};
