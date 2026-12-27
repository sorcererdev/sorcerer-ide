//! What is one change: the edits that are undone together.

use crate::keys::mapping::Typed;

/// The change that is open, if one is.
///
/// A change opens with its first edit. While characters go into the text it stays open, so all that is
/// typed from `i` to `escape` is one: with `n o w` typed, one undo takes the three letters back. It
/// closes when a row of actions ends and characters no longer go into the text, and also after a row
/// that moves a head and edits nothing, such as a click in the middle of typing.
///
/// So `i` and then `escape`, with nothing typed between, is no change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    open: Option<OpenChange>,
}

/// A change with an edit made that more may join.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenChange {
    /// The core's number for what is undone together.
    group: u64,
}

/// What a row did, as far as a change needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowDone {
    /// Whether the core made an edit for it.
    pub edited: bool,
    /// Whether an action ran that is there to move a head, wherever that left it.
    pub moved_a_head: bool,
    /// Where a typed character went before the row, and where it goes after it.
    pub typed_before: Typed,
    pub typed_after: Typed,
}

impl Changes {
    /// The group the next edit names; `None` asks for a new one.
    pub(crate) fn group(&self) -> Option<u64> {
        self.open.as_ref().map(|change| change.group)
    }

    /// The core has made an edit in `group`. That is another group than the open change had when a key
    /// in another window closed that one: the change goes on in the new one.
    pub(crate) fn edited(self, group: u64) -> Changes {
        Changes {
            open: Some(OpenChange { group }),
        }
    }

    /// `row` has ended. The change stays open where a person goes on typing.
    pub(crate) fn after_a_row(self, row: &RowDone) -> Changes {
        if row.typed_after != Typed::IntoTheText || row.is_a_move_while_typing() {
            self.closed()
        } else {
            self
        }
    }

    /// No change is open: the next edit begins one.
    pub(crate) fn closed(self) -> Changes {
        Changes { open: None }
    }
}

impl RowDone {
    fn is_a_move_while_typing(&self) -> bool {
        self.typed_before == Typed::IntoTheText && self.moved_a_head && !self.edited
    }
}
