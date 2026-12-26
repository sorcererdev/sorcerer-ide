//! A selection: where it began, and where its cursor is.

use crate::selections::position::Position;

/// A stretch of text from an anchor, which stays, to a head, which moves and is where the cursor
/// is drawn. The head may be before the anchor. An empty selection has both in one place: it is a
/// cursor and nothing more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    anchor: Position,
    head: Position,
}

impl Selection {
    /// The empty selection at `position`.
    pub fn empty_at(position: Position) -> Selection {
        Selection {
            anchor: position,
            head: position,
        }
    }

    /// Where the selection began.
    pub fn anchor(&self) -> Position {
        self.anchor
    }

    /// Where the cursor is.
    pub fn head(&self) -> Position {
        self.head
    }

    /// Whether the anchor and the head are in one place.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}
