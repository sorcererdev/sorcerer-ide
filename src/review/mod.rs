//! The review feature: what agents changed and no person has looked at yet.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::agent::{AgentNow, AgentSeen};

pub use internals::domain::changed_by::{ChangedBy, CodeChanged};
pub use internals::domain::hunk::{Hunk, HunkNumber};
pub use internals::domain::refusal::ReviewRefusal;
pub use internals::domain::row::{Decided, Group, Row, RowIs, RowSeen, Seen, ToReview};
