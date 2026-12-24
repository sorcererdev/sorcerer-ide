//! Shared by the test files: the example files of the kernel and thin-path designs, the texts
//! made from them, and two ways to build a tree. Each test file uses some of these, so an unused
//! one, or an unused re-export, is not a fault.
#![allow(dead_code, unused_imports)]

pub mod brackets;
pub mod fixed_clock;
pub mod money_test;
pub mod moved_clock;
pub mod serving;
pub mod typescript;

pub use brackets::brackets;
pub use fixed_clock::{A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, VERSION_D, held};
pub use money_test::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST};
pub use moved_clock::MovedClock;
pub use serving::while_serving;
pub use typescript::typescript;
