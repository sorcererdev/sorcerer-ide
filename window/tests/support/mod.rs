//! Shared by the window's test files: a core served in memory, a link whose messages the test brings, the
//! window over them, and keys to press. Each test file uses some of these, so an unused one is not a fault.
#![allow(dead_code, unused_imports)]

pub mod at_work;
pub mod chance;
pub mod core;
pub mod keys;
pub mod link;
pub mod window;

pub use chance::Chance;
pub use core::{A_PATH, Settled, TestCore, VERSION_A, WAIT};
pub use keys::{J_K, goes_on, held_down, key_down, press_as_reported};
pub use link::{Answers, TestLink};
pub use window::{
    all_rows_painted, character_width, click, cursor_painted, frames_until_it_rests, is_near,
    last_key, last_painted, moving_window_of_20_rows, next_answer, next_frame, on_row, row_painted,
    text_of, text_of_the_last_row, window_colored_by, window_of_20_rows, window_on, window_over,
};
