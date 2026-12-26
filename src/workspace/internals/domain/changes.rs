//! The changes of an open file: each with its number, and the last of them kept.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::hash::Version;
use crate::kernel::hex_start::HexStart;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;

use super::author::{Author, Event};
use super::file_path::FilePath;

/// How many of its latest changes an open file keeps. Each key typed is one change and each undo
/// makes as many again, so a long stretch of typing needs thousands.
pub const KEPT_CHANGES: usize = 10_000;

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

/// The number of the last change to each of some files that a caller has seen, `None` for a file it
/// never saw changed.
pub type LastChanges = BTreeMap<FilePath, Option<ChangeNumber>>;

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
    /// How it is taken back, when it was typed.
    typed: Option<Typed>,
}

/// What only a typed change has: how it is taken back.
#[derive(Debug)]
struct Typed {
    /// The change that takes the text after back to the text before, byte for byte. Its offsets are
    /// in the text after.
    reverse: Change,
    /// The number of the typed edit that this one took back, or `None` when it was typed.
    takes_back: Option<ChangeNumber>,
}

impl KeptChange {
    /// This change as a typed one, which keeps its reverse. `takes_back` is the typed edit that it
    /// takes back, if it does.
    ///
    /// The reverse of `(` put in at byte 1,037 takes out `1037..1038`. The reverse of that again is
    /// a moved edit: it brings back at 1,037 the very `(` of the text it was taken out of.
    pub fn typed(self, takes_back: Option<ChangeNumber>) -> KeptChange {
        let reverse = self
            .kept
            .change_back(&self.before)
            .expect("the kept bytes are from the text before");
        KeptChange {
            typed: Some(Typed {
                reverse,
                takes_back,
            }),
            ..self
        }
    }

    /// The change that takes this one back, in the text this one gave, or `None` when this one was
    /// not typed.
    pub fn reverse(&self) -> Option<&Change> {
        self.typed.as_ref().map(|typed| &typed.reverse)
    }

    /// The number of the typed edit that this change took back, or `None` when it took none back.
    pub fn takes_back(&self) -> Option<ChangeNumber> {
        self.typed.as_ref()?.takes_back
    }
}

/// The latest changes of an open file, oldest first, at most [`KEPT_CHANGES`] of them. A file
/// just opened has none, but it may have a last number, from before it was closed. A clone shares
/// the changes.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// The number of the last change to the file's path, kept here or not.
    last: Option<ChangeNumber>,
    /// The last number that this path had when the file was renamed to it. The numbers up to it may
    /// be of changes to another file, which had the path before.
    before_the_rename: Option<ChangeNumber>,
    kept: Arc<VecDeque<Arc<KeptChange>>>,
}

impl Changes {
    /// No changes yet, for a file whose path had its last change numbered `last`: the first one
    /// made here has the number after it. `None` is a path never changed before, which starts at 1.
    pub fn going_on_from(last: Option<ChangeNumber>) -> Changes {
        Changes {
            last,
            ..Changes::default()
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
            before_the_rename: last,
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
            typed: None,
        }
    }

    /// These changes and `change` after them. Past [`KEPT_CHANGES`] the oldest is dropped.
    ///
    /// The row of changes is copied only when a clone of these changes shares it, so a long run of
    /// edits taken back in one request copies it once.
    pub fn then(mut self, change: Arc<KeptChange>) -> Changes {
        self.last = Some(change.made.number);
        let kept = Arc::make_mut(&mut self.kept);
        kept.push_back(change);
        if kept.len() > KEPT_CHANGES {
            kept.pop_front();
        }
        self
    }

    /// The kept changes from the latest one that started from a version `start` fits, oldest first.
    /// There are none when no kept change did.
    ///
    /// With changes from A to B, from B to A and from A to C kept, the start of A gives the last
    /// one alone. With `named`, the number of the last change that the text held, only the change after
    /// that one will do: those are changes 4 to 6, and naming 3 gives all of them.
    pub fn since_the_latest(
        &self,
        start: &HexStart,
        named: Option<ChangeNumber>,
    ) -> Vec<Arc<KeptChange>> {
        let follows = |last: ChangeNumber, change: &KeptChange| change.made.number == last.next();
        let latest = self.kept.iter().rposition(|change| {
            start.fits(&change.made.old.hash()) && named.is_none_or(|last| follows(last, change))
        });
        match latest {
            Some(first) => self.kept.range(first..).cloned().collect(),
            None => Vec::new(),
        }
    }

    /// The kept changes with a higher number than `number`, oldest first; all of them for `None`.
    /// With changes 1 to 3 kept, those after 2 are 3 alone.
    pub fn after(&self, number: Option<ChangeNumber>) -> impl Iterator<Item = &KeptChange> {
        let first = self
            .kept
            .partition_point(|change| Some(change.made.number) <= number);
        self.kept.range(first..).map(Arc::as_ref)
    }

    /// The kept changes whose numbers name one change of the file's path and no more, oldest first.
    /// They are the latest ones, with no gap between them.
    ///
    /// A file with changes 1 and 2 is renamed to a path where another file had change 1. A caller
    /// that names change 1 there may mean either, so only change 2 is given.
    pub fn with_a_number_of_their_own(&self) -> Vec<Arc<KeptChange>> {
        self.kept
            .iter()
            .filter(|change| Some(change.made.number) > self.before_the_rename)
            .cloned()
            .collect()
    }
}
