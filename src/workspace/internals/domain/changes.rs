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
        // A client may name any number, the highest too, which no change ever has.
        ChangeNumber(self.0.saturating_add(1))
    }

    /// The number as a plain integer.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// The last change that a text of a file holds, or that somebody has seen of a file. A file that
/// was never changed since the core started has none yet, and that is as good an answer as a number:
/// a text read then is the one before change 1, and no later one.
///
/// Version A just opened holds `NoneYet`. With `(` typed it holds change 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LastChange {
    /// The text is from before the first change.
    #[default]
    NoneYet,
    /// The change of this number, and all before it.
    Numbered(ChangeNumber),
}

impl LastChange {
    /// The number of the change after this one: 1 when there is none yet.
    pub fn next(self) -> ChangeNumber {
        match self {
            LastChange::NoneYet => ChangeNumber::FIRST,
            LastChange::Numbered(number) => number.next(),
        }
    }

    /// Whether the change `number` is this one or before it. Change 1 is before change 2, and no
    /// change is before the first.
    pub fn holds(self, number: ChangeNumber) -> bool {
        LastChange::Numbered(number) <= self
    }

    /// The number as a plain integer, and 0 for none yet. No change has the number 0.
    pub fn number_or_zero(self) -> u64 {
        match self {
            LastChange::NoneYet => 0,
            LastChange::Numbered(number) => number.get(),
        }
    }

    /// The last change that `number_or_zero` gave `number` for.
    ///
    /// ```
    /// use sorcerer_ide::workspace::{ChangeNumber, LastChange};
    /// assert_eq!(LastChange::of_number_or_zero(0), LastChange::NoneYet);
    /// let first = LastChange::Numbered(ChangeNumber::FIRST);
    /// assert_eq!(LastChange::of_number_or_zero(1), first);
    /// ```
    pub fn of_number_or_zero(number: u64) -> LastChange {
        match number {
            0 => LastChange::NoneYet,
            number => LastChange::Numbered(ChangeNumber(number)),
        }
    }
}

/// Which text is meant by a version that the file may have had more than once, as when a text is typed
/// and taken out again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOfTheVersion {
    /// The latest one, for a caller that has just looked at the file.
    Latest,
    /// The one that holds this last change and no later one, for a caller whose text may be old.
    Holding(LastChange),
}

/// The last change to each of some files that a caller has seen. A file that is not named is one the
/// caller says nothing of.
pub type LastChanges = BTreeMap<FilePath, LastChange>;

/// One change made to an open file. `(` put in version A at byte 1,037 is number 1, from A to B,
/// with one edit, which replaces the empty range `1037..1037` by `(`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeMade {
    pub number: ChangeNumber,
    /// The version of the text before the change.
    pub old: Version,
    /// The version of `text`.
    pub new: Version,
    /// The text before the change, of version `old`.
    pub before: Text,
    /// The edits, in order. Each one's offsets are in the text the edits before it left.
    pub edits: Vec<Edit>,
    /// The text after the change.
    pub text: Text,
    pub author: Author,
    /// The number of the typed edit that this change took back, or `None` when it took none back. `(` typed as
    /// change 1 and taken back is change 2, which has `Some(1)`; the redo is change 3, with `Some(2)`.
    pub takes_back: Option<ChangeNumber>,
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
            takes_back: self.takes_back,
            before: self.before.clone(),
            edits: self.edits.clone(),
            text: self.text.clone(),
        }
    }

    /// The file and the change that `event` tells of, as `ChangeMade::event` was given them, or `None` when it
    /// tells of no change to a text.
    pub fn told_by(event: &Event) -> Option<(&FilePath, ChangeMade)> {
        let Event::FileChanged {
            file,
            old,
            new,
            author,
            number,
            takes_back,
            before,
            edits,
            text,
        } = event
        else {
            return None;
        };
        let change = ChangeMade {
            number: *number,
            old: *old,
            new: *new,
            before: before.clone(),
            edits: edits.clone(),
            text: text.clone(),
            author: *author,
            takes_back: *takes_back,
        };
        Some((file, change))
    }
}

/// A change as the workspace keeps it: what was made, and which bytes came through it.
#[derive(Debug)]
pub struct KeptChange {
    pub made: ChangeMade,
    /// The bytes of the text before that are still in the text after, and where.
    pub kept: Kept,
    /// How it is taken back, when it was typed: the change that takes the text after back to the text before,
    /// byte for byte. Its offsets are in the text after.
    reverse: Option<Change>,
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
            .change_back(&self.made.before)
            .expect("the kept bytes are from the text before");
        KeptChange {
            made: ChangeMade {
                takes_back,
                ..self.made
            },
            reverse: Some(reverse),
            ..self
        }
    }

    /// The change that takes this one back, in the text this one gave, or `None` when this one was
    /// not typed.
    pub fn reverse(&self) -> Option<&Change> {
        self.reverse.as_ref()
    }
}

/// The latest changes of an open file, oldest first, at most [`KEPT_CHANGES`] of them. A file
/// just opened has none, but it may have a last number, from another that was at its path. A clone shares
/// the changes.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// The last change to the file's path, kept here or not.
    last: LastChange,
    /// The last change that this path had when the file was renamed to it. The numbers up to it may
    /// be of changes to another file, which had the path before.
    before_the_rename: LastChange,
    kept: Arc<VecDeque<Arc<KeptChange>>>,
}

impl Changes {
    /// No changes yet, for a file whose path had its last change numbered `last`: the first one
    /// made here has the number after it. A path never changed before starts at 1.
    pub fn going_on_from(last: LastChange) -> Changes {
        Changes {
            last,
            ..Changes::default()
        }
    }

    /// The last change to the file's path, which the next one goes on from.
    pub fn last_change(&self) -> LastChange {
        self.last
    }

    /// These changes under a path whose own last number was `last`: the next change goes on from
    /// the higher of the two. A file with 1 change, renamed to a path that had 3, goes on with 4.
    pub fn under_a_path_that_had(&self, last: LastChange) -> Changes {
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
            number: self.last.next(),
            old: before.version(),
            new: applied.text.version(),
            before: before.clone(),
            edits: change.edits,
            text: applied.text,
            author,
            takes_back: None,
        };
        KeptChange {
            made,
            kept: applied.kept,
            reverse: None,
        }
    }

    /// These changes and `change` after them. Past [`KEPT_CHANGES`] the oldest is dropped.
    ///
    /// The row of changes is copied only when a clone of these changes shares it, so a long run of
    /// edits taken back in one request copies it once.
    pub fn then(mut self, change: Arc<KeptChange>) -> Changes {
        self.last = LastChange::Numbered(change.made.number);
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
    /// one alone. When `time` names the last change that the text held, only the change right after
    /// that one will do: those are changes 1 to 3, and naming none yet gives all of them.
    pub fn since_the_latest(
        &self,
        start: &HexStart,
        time: TimeOfTheVersion,
    ) -> Vec<Arc<KeptChange>> {
        let is_the_time = |change: &KeptChange| match time {
            TimeOfTheVersion::Latest => true,
            TimeOfTheVersion::Holding(last) => change.made.number == last.next(),
        };
        let latest = self
            .kept
            .iter()
            .rposition(|change| start.fits(&change.made.old.hash()) && is_the_time(change));
        match latest {
            Some(first) => self.kept.range(first..).cloned().collect(),
            None => Vec::new(),
        }
    }

    /// The kept changes after `last`, oldest first; all of them when that is none yet.
    /// With changes 1 to 3 kept, those after 2 are 3 alone.
    pub fn after(&self, last: LastChange) -> impl Iterator<Item = &KeptChange> {
        let first = self
            .kept
            .partition_point(|change| last.holds(change.made.number));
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
            .filter(|change| !self.before_the_rename.holds(change.made.number))
            .cloned()
            .collect()
    }
}
