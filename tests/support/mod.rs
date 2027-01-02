//! Shared by the test files: the example files of the kernel, thin-path and missing-edits designs,
//! the texts made from them, and two ways to build a tree. Each test file uses some of these, so an
//! unused one, or an unused re-export, is not a fault.
#![allow(dead_code, unused_imports)]

pub mod blocks;

pub mod blocks_core;
pub mod brackets;
pub mod clock;
pub mod definitions_over;
pub mod document_core;
pub mod file_changed;
pub mod fixed_clock;
pub mod flat_core;
pub mod four_languages;
pub mod git_folder;
pub mod history_core;
pub mod kept_record;
pub mod lines_of_nodes;
pub mod money_test;
pub mod moved_clock;
pub mod partly;
pub mod review_core;
pub mod review_over;
pub mod serving;
pub mod task_core;
pub mod tasks_over;
pub mod the_program;
pub mod told_after;
pub mod typescript;
pub mod watched_core;

pub use blocks::{after_edits, one_above_the_other, places_of};
pub use brackets::brackets;
pub use clock::{
    AGREE_TEST, CLOCK_A, CLOCK_B, CLOCK_C, CLOCK_D, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH,
};
pub use definitions_over::{definitions_nobody_reads, definitions_over};
pub use file_changed::{file_changed, taking_back};
pub use fixed_clock::{A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, VERSION_D, held};
pub use four_languages::{files_of_the_four_languages, path_in_the_repository};
pub use money_test::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST};
pub use moved_clock::MovedClock;
pub use review_over::review_over;
pub use serving::while_serving;
pub use tasks_over::tasks_over;
pub use told_after::{told, told_after, with_no_list_numbers};
pub use typescript::typescript;
