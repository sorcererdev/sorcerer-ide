//! The definitions feature: finds the definitions and the files of the repository by a few letters.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The vocabulary that its commands and queries speak in is re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::lines_found::FoundLine;
pub use internals::domain::repository::{FoundRow, IgnoredFiles, Rest, What};
pub use internals::domain::shared_list::ReadingDue;
