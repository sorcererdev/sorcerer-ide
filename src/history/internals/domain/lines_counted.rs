//! How many lines a version changed.

use crate::kernel::compared_lines::{LineIs, compared_lines};

/// The longest text whose changed lines are counted, in lines.
pub const LONGEST_COUNTED: usize = 1_000;

/// How many lines came and how many went. A line that changed is one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinesCounted {
    pub new: usize,
    pub gone: usize,
}

impl LinesCounted {
    /// From `old` to `new`. `None` where one of them has more than 1,000 lines: a person who waits for a list of 100
    /// versions does not wait for that.
    pub fn between(old: &str, new: &str) -> Option<LinesCounted> {
        let is_short = |text: &str| text.lines().count() <= LONGEST_COUNTED;
        if !is_short(old) || !is_short(new) {
            return None;
        }
        let lines = compared_lines(old, new);
        let count = |is: LineIs| lines.iter().filter(|line| line.is == is).count();
        Some(LinesCounted {
            new: count(LineIs::New),
            gone: count(LineIs::Gone),
        })
    }
}
