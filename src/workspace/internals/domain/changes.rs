//! The changes of an open file: each with its number, and the last of them kept.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::hash::Version;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;

use super::author::{Author, Event};
use super::file_path::FilePath;

/// How many of its latest changes an open file keeps.
pub const KEPT_CHANGES: usize = 256;

/// The number of a change to an open file: the first change after the file is opened is 1, the
/// next 2, and so on. A version says what the text is; the number says which change came first.
///
/// `ChangeNumber::FIRST.next().get()` is 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChangeNumber(u64);

impl ChangeNumber {
    /// The number of a file's first change since it was opened.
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
    /// The bytes of the text before that are still in the text after, and where.
    pub kept: Kept,
    /// The bytes the change brought back from an older version, as `Applied` gives them.
    pub brought_back: Vec<Kept>,
}

/// The latest changes of an open file, oldest first, at most [`KEPT_CHANGES`] of them. A file
/// just opened has none. A clone shares the changes.
#[derive(Clone, Debug, Default)]
pub struct Changes(VecDeque<Arc<KeptChange>>);

impl Changes {
    /// The change `author` makes next to the text `before`, by the edits of `change`, which gave
    /// `applied`. It has the number after the latest one's, or 1 when there is none.
    pub fn next(
        &self,
        before: &Text,
        change: Change,
        applied: Applied,
        author: Author,
    ) -> KeptChange {
        let latest = self.0.back().map(|latest| latest.made.number);
        let made = ChangeMade {
            number: latest.map_or(ChangeNumber::FIRST, ChangeNumber::next),
            old: before.version(),
            new: applied.text.version(),
            edits: change.edits,
            text: applied.text,
            author,
        };
        KeptChange {
            made,
            kept: applied.kept,
            brought_back: applied.brought_back,
        }
    }

    /// These changes and `change` after them. Past [`KEPT_CHANGES`] the oldest is dropped.
    pub fn then(&self, change: Arc<KeptChange>) -> Changes {
        let mut after = self.0.clone();
        after.push_back(change);
        if after.len() > KEPT_CHANGES {
            after.pop_front();
        }
        Changes(after)
    }
}
