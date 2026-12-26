//! The bindings the view starts with: two rows in code, until a mapping is read from a file.

use crate::keys::key::Key;

/// A move of the cursor by one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMove {
    Down,
    Up,
}

/// What is bound, one row for each key.
const STARTING_TABLE: [(Key, LineMove); 2] = [
    (Key::Typed('j'), LineMove::Down),
    (Key::Typed('k'), LineMove::Up),
];

/// The move `key` is bound to: down for `j`, up for `k`, and `None` for any other key.
pub fn bound_to(key: &Key) -> Option<LineMove> {
    STARTING_TABLE
        .iter()
        .find_map(|(bound, line_move)| (bound == key).then_some(*line_move))
}
