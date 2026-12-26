//! Where an edit is made in a file, and the file before and after it, for the checks that an edit
//! does no more than was asked (§5.11).

use std::ops::Range;

use crate::kernel::carry::Map;
use crate::kernel::edit::Change;
use crate::kernel::kept::Applied;

use super::open_file::SettledFile;

/// An edit of one place, not yet made: the text it gives, and where it is.
pub struct PlannedEdit {
    /// The edits themselves, as the event of the change will give them.
    pub change: Change,
    /// The text `change` makes of the file's, and the bytes that come through it.
    pub applied: Applied,
    pub place: EditedPlace,
}

/// The place of one edit. For a test of 276 bytes put in at byte 1,266 of version A of
/// `tests/clock.rs`, below node 113, they are `1266..1266`, `1266..1542` and 113.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedPlace {
    /// The bytes taken out of the file before. Empty for an insert.
    pub taken_out: Range<usize>,
    /// The bytes put in, as they stand in the file after. Empty for a delete.
    pub put_in: Range<usize>,
    /// The node of the file before that names the place: the one the text is put beside, or the
    /// one replaced or deleted.
    pub node: u32,
}

/// An edit made between two clean parses, as the checks see it. `map` says where each node of
/// `before` went in `after`.
pub struct EditMade<'a> {
    pub before: &'a SettledFile,
    pub after: &'a SettledFile,
    pub map: &'a Map,
    pub place: &'a EditedPlace,
}

impl EditMade<'_> {
    /// Whether the node of the file before stands wholly beside the edit: above it or below it, and
    /// neither in it nor around it. A node with no bytes, as the file's own node is in an empty
    /// file, stands beside nothing: it may be the one replaced.
    pub fn is_beside(&self, position: u32) -> bool {
        let node = &self.before.tree().nodes()[position as usize].range;
        let taken_out = &self.place.taken_out;
        !node.is_empty() && (node.end <= taken_out.start || taken_out.end <= node.start)
    }

    /// Whether some of the node of the file before is outside what was taken out: it stands beside
    /// the edit or around it.
    pub fn is_beside_or_around(&self, position: u32) -> bool {
        let node = &self.before.tree().nodes()[position as usize].range;
        let taken_out = &self.place.taken_out;
        node.start < taken_out.start || taken_out.end < node.end
    }

    /// The position in the file after of the node at `position` of the file before, if it is there.
    pub fn now(&self, position: u32) -> Option<u32> {
        self.map.new_of(position).map(|pair| pair.new)
    }
}
