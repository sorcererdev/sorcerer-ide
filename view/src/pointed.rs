//! What the pointer or the wheel did, for the action bound to it to read.

use crate::keys::lookup::Pressed;
use crate::selections::position::Position;

/// One thing done with the pointer. A click and a drag have the place in the text nearest to the
/// pointer as it was then, or `None` where no text is shown. While one waits in line its place stays
/// on its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointed {
    Click(Option<Position>),
    Drag(Option<Position>),
    /// The wheel turned by `rows`: down when positive.
    Wheel {
        rows: i32,
    },
}

impl Pointed {
    /// What a mapping binds it as.
    pub(crate) fn pressed(self) -> Pressed {
        match self {
            Pointed::Click(_) => Pressed::Click,
            Pointed::Drag(_) => Pressed::Drag,
            Pointed::Wheel { .. } => Pressed::Wheel,
        }
    }

    /// Whether it ends a sequence of keys that has begun. The wheel leaves it.
    pub(crate) fn ends_a_sequence(self) -> bool {
        match self {
            Pointed::Click(_) | Pointed::Drag(_) => true,
            Pointed::Wheel { .. } => false,
        }
    }

    /// The place in the text it is at. The wheel has none.
    pub(crate) fn position(self) -> Option<Position> {
        match self {
            Pointed::Click(position) | Pointed::Drag(position) => position,
            Pointed::Wheel { .. } => None,
        }
    }

    /// The same with its place, if it has one, gone to where `moved` says.
    pub(crate) fn with_its_place(self, moved: impl Fn(Position) -> Option<Position>) -> Pointed {
        match self {
            Pointed::Click(position) => Pointed::Click(position.and_then(moved)),
            Pointed::Drag(position) => Pointed::Drag(position.and_then(moved)),
            Pointed::Wheel { .. } => self,
        }
    }

    /// The rows the wheel turned.
    pub(crate) fn rows_turned(self) -> Option<i32> {
        match self {
            Pointed::Click(_) | Pointed::Drag(_) => None,
            Pointed::Wheel { rows } => Some(rows),
        }
    }
}
