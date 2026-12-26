//! What the pointer or the wheel did, for the action bound to it to read.

use crate::input::Pointer;
use crate::keys::lookup::Pressed;

/// One thing done with the pointer. It is there only while the actions bound to it run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointed {
    Click(Pointer),
    Drag(Pointer),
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

    /// Where the pointer is. The wheel does not say.
    pub(crate) fn pointer(self) -> Option<Pointer> {
        match self {
            Pointed::Click(pointer) | Pointed::Drag(pointer) => Some(pointer),
            Pointed::Wheel { .. } => None,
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
