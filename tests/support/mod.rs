//! Shared by the test files: the example file of the kernel design, the texts made from it, and
//! two ways to build a tree. Each test file uses some of these, so an unused one, or an unused
//! re-export, is not a fault.
#![allow(dead_code, unused_imports)]

pub mod brackets;
pub mod money_test;
pub mod typescript;

pub use brackets::brackets;
pub use money_test::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST};
pub use typescript::typescript;
