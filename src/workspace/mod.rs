//! The workspace feature: the code as it is now: the open files, the one way to change code, and
//! saving it.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use internals::domain::author::{Author, Event, SessionNumber};
pub use internals::domain::changes::{
    ChangeMade, ChangeNumber, KEPT_CHANGES, LastChange, LastChanges, TimeOfTheVersion,
};
pub use internals::domain::definition::Definition;
pub use internals::domain::events_announced::EventsAnnounced;
pub use internals::domain::file_mark::FileMark;
pub use internals::domain::file_path::{FilePath, Spelling};
pub use internals::domain::file_text::FileText;
pub use internals::domain::finding::{EdgesKept, MarkedFile, NodeFound, NodeSought, NodesFound};
pub use internals::domain::folder::{Entry, EntryIs, FolderPath, ToGit};
pub use internals::domain::held_node::{Beside, HeldNode, ShortForm, short_id};
pub use internals::domain::listed_definition::ListedDefinition;
pub use internals::domain::node_line::NodeLine;
pub use internals::domain::node_mark::{NodeMark, Rank};
pub use internals::domain::node_now::NodeNow;
pub use internals::domain::refusal::{NewText, ReadAgain, Refusal};
pub use internals::domain::text_edit::TextEdit;
pub use internals::domain::whole_lines::WholeLines;
pub use queries::nodes_of_whole_lines::NodesOfWholeLines;
pub use queries::text_and_definitions::TextAndDefinitions;
