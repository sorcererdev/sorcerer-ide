//! Shared by the view's test files: a core served in memory, a link that records what it was
//! asked, and keys to press. Each test file uses some of these, so an unused one is not a fault.
#![allow(dead_code, unused_imports)]

pub mod asked;

pub mod by_hand;

pub mod chance;

pub mod clipboard;

pub mod core;

pub mod documents;

pub mod found_list;
pub mod keys;
pub mod recording_link;
pub mod task_agents;
pub mod tree;
pub mod two_buffers;
pub mod versions;
pub mod wrapped;

pub use chance::Chance;

pub use clipboard::Clipboard;

pub use core::{A_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, VERSION_A};

pub use documents::{
    anchor_and_head, block, document, document_at, head, lost_block, put_the_head_at, rows_drawn,
    run, typed_at, view_of_blocks_with_mapping, whole_file,
};
pub use keys::{Desk, press, view_with_mapping};
pub use recording_link::RecordingLink;
