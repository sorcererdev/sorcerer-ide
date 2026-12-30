//! What the pointer or the wheel did, for the action bound to it to read.

use crate::keys::lookup::Press;
use crate::selections::position::Position;
use crate::tree_rows::RowName;

/// One thing done with the pointer. A click and a drag on the text have the place in it nearest to the
/// pointer as it was then, or `None` where no text is shown. While one waits in line its place stays
/// on its text, and a click on the tree stays on its row in the same way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pointed {
    Click(Option<Position>),
    Drag(Option<Position>),
    /// The wheel turned by `rows` over the text, or with the panel over it: down when positive.
    Wheel {
        rows: i32,
    },
    /// A click on this row of the tree. `None` below the last one.
    ClickBeside(Option<RowName>),
    /// The wheel turned by `rows` over the tree.
    WheelBeside {
        rows: i32,
    },
}

impl Pointed {
    /// What a mapping binds it as.
    pub(crate) fn pressed(&self) -> Press {
        match self {
            Pointed::Click(_) | Pointed::ClickBeside(_) => Press::Click,
            Pointed::Drag(_) => Press::Drag,
            Pointed::Wheel { .. } | Pointed::WheelBeside { .. } => Press::Wheel,
        }
    }

    /// Whether it ends a sequence of keys that has begun. The wheel leaves it.
    pub(crate) fn ends_a_sequence(&self) -> bool {
        match self {
            Pointed::Click(_) | Pointed::Drag(_) | Pointed::ClickBeside(_) => true,
            Pointed::Wheel { .. } | Pointed::WheelBeside { .. } => false,
        }
    }

    /// The place in the text it is at. The wheel has none, nor has what is done on the tree.
    pub(crate) fn position(&self) -> Option<Position> {
        match self {
            Pointed::Click(position) | Pointed::Drag(position) => *position,
            Pointed::Wheel { .. } | Pointed::ClickBeside(_) | Pointed::WheelBeside { .. } => None,
        }
    }

    /// The row of the tree that was clicked.
    pub(crate) fn row_of_the_tree(&self) -> Option<&RowName> {
        match self {
            Pointed::ClickBeside(row) => row.as_ref(),
            Pointed::Click(_)
            | Pointed::Drag(_)
            | Pointed::Wheel { .. }
            | Pointed::WheelBeside { .. } => None,
        }
    }

    /// The same with its place in the text, if it has one, gone to where `moved` says.
    pub(crate) fn with_its_place(self, moved: impl Fn(Position) -> Option<Position>) -> Pointed {
        match self {
            Pointed::Click(position) => Pointed::Click(position.and_then(moved)),
            Pointed::Drag(position) => Pointed::Drag(position.and_then(moved)),
            Pointed::Wheel { .. } | Pointed::ClickBeside(_) | Pointed::WheelBeside { .. } => self,
        }
    }

    /// The rows the wheel turned.
    pub(crate) fn rows_turned(&self) -> Option<i32> {
        match self {
            Pointed::Click(_) | Pointed::Drag(_) | Pointed::ClickBeside(_) => None,
            Pointed::Wheel { rows } | Pointed::WheelBeside { rows } => Some(*rows),
        }
    }
}
