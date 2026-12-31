//! The history feature: what the code was: each change on its way to a store that keeps it for good.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::change_to_keep::{
    By, ChangeInLine, FileOfAChange, How, PersonNamed, ReadyChange, WasThere,
};
pub use internals::domain::history_refusal::HistoryRefusal;
pub use internals::domain::kept_version::{
    Before, CameToBe, DefinitionNamed, GoesOnFrom, KeptVersion, MadeBy, VersionId,
};
pub use internals::domain::line::{IsKept, MOST_IN_LINE};
pub use internals::domain::lines_counted::LinesCounted;
pub use internals::domain::shared_line::TRIED_AFTER_THE_END;
