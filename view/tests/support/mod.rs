//! Shared by the view's test files: a core served in memory, a link that records what it was
//! asked, and keys to press. Each test file uses some of these, so an unused one is not a fault.
#![allow(dead_code, unused_imports)]

pub mod core;
pub mod keys;
pub mod recording_link;

pub use core::{A_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, VERSION_A};
pub use keys::{press, view_with_mapping};
pub use recording_link::RecordingLink;
