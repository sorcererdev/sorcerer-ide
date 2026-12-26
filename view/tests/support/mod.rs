//! Shared by the view's test files: a core served in memory, and a link that records what it was
//! asked. Each test file uses some of these, so an unused one is not a fault.
#![allow(dead_code, unused_imports)]

pub mod core;
pub mod recording_link;

pub use core::{A_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, VERSION_A};
pub use recording_link::RecordingLink;
