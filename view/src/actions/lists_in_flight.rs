//! The lists of the blocks that are taken while edits have no answer, and where the edits then leave the heads.

use sorcerer_ide::protocol::messages::WireBlockChange;

use crate::actions::edits::Landing;
use crate::copy::DocumentCopy;
use crate::selections::through_the_list::ThroughTheList;

/// A list that was taken while edits had no answer, or a document read before they were sent: the copy just
/// before it, and just after.
pub(crate) struct ListInFlight {
    before: DocumentCopy,
    after: DocumentCopy,
}

impl ListInFlight {
    pub(crate) fn of(before: DocumentCopy, after: DocumentCopy) -> ListInFlight {
        ListInFlight { before, after }
    }

    /// The copy as it was before the list was taken.
    pub(crate) fn before(&self) -> &DocumentCopy {
        &self.before
    }

    /// Those of `changes` that the text of the list has, and those that came after it. The changes of a file are
    /// numbered in one row for all its blocks, so the last that any block of it has tells the two apart.
    fn had_and_later(
        &self,
        changes: &[WireBlockChange],
    ) -> (Vec<WireBlockChange>, Vec<WireBlockChange>) {
        let has = |change: &WireBlockChange| {
            let file = self.before.file_of(change.block);
            let last = file.and_then(|file| self.after.last_change_to(file));
            last.is_some_and(|last| change.number <= last)
        };
        changes.iter().cloned().partition(has)
    }

    /// `landing`, which went through the changes `had` of the list's text, in the blocks that the list has. A
    /// block whose edges stayed keeps it at its byte. `own` is the number of the edit that it is of.
    ///
    /// Only a finding of the core moves the edges of a block, so one with the same finding on both sides kept them.
    fn carry(
        &self,
        landing: Landing,
        had: &[WireBlockChange],
        own: Option<u64>,
    ) -> Option<Landing> {
        let block = landing.at.block;
        let finding = self.before.finding_of(block);
        if finding.is_some() && finding == self.after.finding_of(block) {
            return Some(landing);
        }
        let (before, _) = self.before.clone().after_changes(had);
        let through = ThroughTheList::of(before.blocks(), self.after.blocks());
        if had.iter().any(|change| Some(change.number) == own) {
            landing.carried(&through)
        } else {
            landing.carried_before_its_edit(&through)
        }
    }
}

/// Where `landing` is once the core has made its edit. It goes through `changes`, all that happened since the
/// text it was measured in, and through each of `lists` at its place among them. `own` is the number of the
/// change that made the edit. `None` where a list left no text to land in.
///
/// An `x` is typed behind the `b` of `a\nb\n`, block 1, at byte 3. The core has made `b` block 2 before it
/// makes the edit. The landing goes through the list first, to byte 1 of block 2, and then behind the `x`, to
/// byte 2. Had the core made the `x` first, it would go to byte 4 of block 1, and then to the same place.
pub(crate) fn landed(
    landing: Landing,
    own: Option<u64>,
    changes: &[WireBlockChange],
    lists: &[ListInFlight],
) -> Option<Landing> {
    let Some((list, later_lists)) = lists.split_first() else {
        return Some(landing.followed(own, changes));
    };
    let (had, later) = list.had_and_later(changes);
    let in_the_list = list.carry(landing.followed(own, &had), &had, own)?;
    landed(in_the_list, own, &later, later_lists)
}
