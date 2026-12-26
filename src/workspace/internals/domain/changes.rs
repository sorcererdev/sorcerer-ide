//! The changes of an open file: each with its number, and the last of them kept.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::hash::Version;
use crate::kernel::hex_start::HexStart;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;

use super::author::{Author, Event};
use super::file_path::FilePath;

/// How many of its latest changes an open file keeps.
pub const KEPT_CHANGES: usize = 256;

/// The number of a change to an open file: the first change to its path is 1, the
/// next 2, and so on. A version says what the text is; the number says which change came first.
///
/// The numbers of a path never begin again while the core runs. A file changed 3 times, deleted and
/// made again goes on with 4, so an old number never names someone else's change. A renamed file
/// goes on from the higher of its own last number and its new path's.
///
/// `ChangeNumber::FIRST.next().get()` is 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChangeNumber(u64);

impl ChangeNumber {
    /// The number of the first change to a path since the core started.
    pub const FIRST: ChangeNumber = ChangeNumber(1);

    /// The number of the change after this one.
    pub fn next(self) -> ChangeNumber {
        ChangeNumber(self.0 + 1)
    }

    /// The number as a plain integer.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// One change made to an open file. `(` put in version A at byte 1,037 is number 1, from A to B,
/// with one edit, which replaces the empty range `1037..1037` by `(`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeMade {
    pub number: ChangeNumber,
    /// The version of the text before the change.
    pub old: Version,
    /// The version of `text`.
    pub new: Version,
    /// The edits, in order. Each one's offsets are in the text the edits before it left.
    pub edits: Vec<Edit>,
    /// The text after the change.
    pub text: Text,
    pub author: Author,
}

impl ChangeMade {
    /// The event that tells of this change to `file`.
    pub fn event(&self, file: &FilePath) -> Event {
        Event::FileChanged {
            file: file.clone(),
            old: self.old,
            new: self.new,
            author: self.author,
            number: self.number,
            edits: self.edits.clone(),
            text: self.text.clone(),
        }
    }
}

/// A change as the workspace keeps it: what was made, and which bytes came through it.
#[derive(Debug)]
pub struct KeptChange {
    pub made: ChangeMade,
    /// The text before the change, of version `made.old`.
    pub before: Text,
    /// The bytes of the text before that are still in the text after, and where.
    pub kept: Kept,
    /// The bytes the change brought back from an older version, as `Applied` gives them.
    pub brought_back: Vec<Kept>,
}

/// The latest changes of an open file, oldest first, at most [`KEPT_CHANGES`] of them. A file
/// just opened has none, but it may have a last number, from before it was closed. A clone shares
/// the changes.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// The number of the last change to the file's path, kept here or not.
    last: Option<ChangeNumber>,
    kept: VecDeque<Arc<KeptChange>>,
}

impl Changes {
    /// No changes yet, for a file whose path had its last change numbered `last`: the first one
    /// made here has the number after it. `None` is a path never changed before, which starts at 1.
    pub fn going_on_from(last: Option<ChangeNumber>) -> Changes {
        Changes {
            last,
            kept: VecDeque::new(),
        }
    }

    /// The number the next change goes on from, or `None` when there has been none.
    pub fn last_number(&self) -> Option<ChangeNumber> {
        self.last
    }

    /// These changes under a path whose own last number was `last`: the next change goes on from
    /// the higher of the two. A file with 1 change, renamed to a path that had 3, goes on with 4.
    pub fn under_a_path_that_had(&self, last: Option<ChangeNumber>) -> Changes {
        Changes {
            last: self.last.max(last),
            kept: self.kept.clone(),
        }
    }

    /// The change `author` makes next to the text `before`, by the edits of `change`, which gave
    /// `applied`. It has the number after the last one's, or 1 when there is none.
    pub fn next(
        &self,
        before: &Text,
        change: Change,
        applied: Applied,
        author: Author,
    ) -> KeptChange {
        let made = ChangeMade {
            number: self.last.map_or(ChangeNumber::FIRST, ChangeNumber::next),
            old: before.version(),
            new: applied.text.version(),
            edits: change.edits,
            text: applied.text,
            author,
        };
        KeptChange {
            made,
            before: before.clone(),
            kept: applied.kept,
            brought_back: applied.brought_back,
        }
    }

    /// These changes and `change` after them. Past [`KEPT_CHANGES`] the oldest is dropped.
    pub fn then(&self, change: Arc<KeptChange>) -> Changes {
        let last = Some(change.made.number);
        let mut kept = self.kept.clone();
        kept.push_back(change);
        if kept.len() > KEPT_CHANGES {
            kept.pop_front();
        }
        Changes { last, kept }
    }

    /// The kept changes from the latest one that started from a version `start` fits, oldest first.
    /// There are none when no kept change did.
    ///
    /// With changes from A to B, from B to A and from A to C kept, the start of A gives the last
    /// one alone.
    pub fn since_the_latest(&self, start: &HexStart) -> Vec<Arc<KeptChange>> {
        let latest = self
            .kept
            .iter()
            .rposition(|change| start.fits(&change.made.old.hash()));
        match latest {
            Some(first) => self.kept.range(first..).cloned().collect(),
            None => Vec::new(),
        }
    }
}
