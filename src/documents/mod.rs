//! The documents feature: named, ordered lists of blocks, each a stretch of one file.
//!
//! It is reached only through its commands and queries, which take the feature that `main.rs`
//! builds. Its `internals` (domain, ports and adapters) are private: no other feature can reach
//! them. The types its commands and queries take and give back are re-exported here.

pub mod commands;
mod internals;
pub mod main;
pub mod queries;

pub use commands::add_blocks::MOST_BLOCKS_IN_A_CALL;

pub use commands::remove_blocks::RemovedOrNot;
pub use internals::domain::adding::{BlocksInside, ByteInFile};
pub use internals::domain::block::{BlockNow, BlockNumber, BlockState};
pub use internals::domain::block_change::{BlockChange, BlockEdit};
pub use internals::domain::block_text_edit::BlockTextEdit;
pub use internals::domain::brought::{AgentNamed, Brought, WasCut, Why};
pub use internals::domain::closing::Shut;
pub use internals::domain::cursors::{CursorOfAWindow, WindowNumber};
pub use internals::domain::document::{DocumentNow, Place};
pub use internals::domain::document_event::DocumentEvent;
pub use internals::domain::document_name::DocumentName;
pub use internals::domain::finding::FindingNumber;
pub use internals::domain::groups::{GroupNumber, InGroup};
pub use internals::domain::list_number::ListNumber;
pub use internals::domain::moving::Direction;
pub use internals::domain::offers::{MOST_OFFERED, Offered};
pub use internals::domain::refusal::DocumentsRefusal;
pub use internals::domain::role::{Asking, AskingState, Begins, PlaceAsked, Role, RoleKind, Sent};
pub use queries::every_block::{BlockListed, ShownOrAway};
pub use queries::nodes_to_add::NodeToAdd;
pub use queries::place_in_block::PlaceInFile;
