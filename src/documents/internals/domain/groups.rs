//! The groups of a document: which typed edits are one undo, and in what order they are undone.

use std::fmt;
use std::sync::Arc;

use crate::workspace::{ChangeNumber, FilePath, Refusal};

use super::own_changes::BlockBytes;
use super::refusal::DocumentsRefusal;

/// How many groups a document keeps. The oldest is dropped when one more is made.
const KEPT_GROUPS: usize = 1_024;

/// The number of a group of typed edits, from 1 in each document. It is never used twice there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupNumber(pub u64);

impl GroupNumber {
    /// The number of a document's first group.
    pub const FIRST: GroupNumber = GroupNumber(1);

    fn next(self) -> GroupNumber {
        GroupNumber(self.0 + 1)
    }
}

impl fmt::Display for GroupNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Which group typed edits go into. All that is typed from `i` to Escape is one undo: the first key
/// makes a new group, and the others name the number it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InGroup {
    New,
    Numbered(GroupNumber),
}

/// The way the newest group is turned: undone, or made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

impl Way {
    /// The refusal when no group is left to turn this way.
    pub fn nothing_left(self) -> DocumentsRefusal {
        match self {
            Way::Undo => DocumentsRefusal::NothingToUndo,
            Way::Redo => DocumentsRefusal::NothingToRedo,
        }
    }
}

/// One change to a file that was typed in the document, or that undid or redid what was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedChange {
    pub file: FilePath,
    pub number: ChangeNumber,
    /// The bytes that each block typed in had just before the change. When the change is taken back,
    /// they say which block a text that comes back belongs to.
    pub held_before: Vec<BlockBytes>,
}

/// Typed edits that are undone and redone together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub number: GroupNumber,
    /// In the order they were made. They are shared between copies of a document, as a long stretch
    /// of typing has thousands.
    pub changes: Vec<Arc<TypedChange>>,
}

/// The groups of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Groups {
    /// Those to undo, the newest last, at most [`KEPT_GROUPS`].
    made: Vec<Arc<Group>>,
    /// Those to redo, the one undone last at the end. Each holds the changes that undid it.
    undone: Vec<Arc<Group>>,
    /// The last number given out.
    last: Option<GroupNumber>,
}

impl Groups {
    /// The number of the group that `asked` names: the next one for a new group. Only the newest
    /// group made can be added to: any other number is refused as `GroupClosed`, and so is that of a
    /// group that was undone.
    pub fn number_for(&self, asked: InGroup) -> Result<GroupNumber, DocumentsRefusal> {
        match asked {
            InGroup::New => Ok(self.last.map_or(GroupNumber::FIRST, GroupNumber::next)),
            InGroup::Numbered(group) if self.newest_made() == Some(group) => Ok(group),
            InGroup::Numbered(group) => Err(DocumentsRefusal::GroupClosed { group }),
        }
    }

    fn newest_made(&self) -> Option<GroupNumber> {
        self.made.last().map(|group| group.number)
    }

    /// The groups once `changes` were typed in the group `number`, which `number_for` gave. Those
    /// undone are forgotten: what is typed now takes their place. With no changes nothing was typed, and
    /// the groups stay as they are.
    pub fn typed(mut self, number: GroupNumber, changes: Vec<TypedChange>) -> Groups {
        if changes.is_empty() {
            return self;
        }
        if self.newest_made() != Some(number) {
            self.made.push(Arc::new(Group {
                number,
                changes: Vec::new(),
            }));
        }
        let newest = self.made.last_mut().expect("the group was just put there");
        let changes = changes.into_iter().map(Arc::new);
        Arc::make_mut(newest).changes.extend(changes);
        let too_many = self.made.len().saturating_sub(KEPT_GROUPS);
        self.made.drain(..too_many);
        Groups {
            made: self.made,
            undone: Vec::new(),
            last: self.last.max(Some(number)),
        }
    }

    /// The group that is turned next that way.
    pub fn newest(&self, way: Way) -> Option<&Arc<Group>> {
        match way {
            Way::Undo => self.made.last(),
            Way::Redo => self.undone.last(),
        }
    }

    /// The groups once the newest was turned that way, by `changes`. It is now the newest the other
    /// way, and holds those: taking them back turns it again.
    pub fn turned(mut self, way: Way, changes: Vec<TypedChange>) -> Groups {
        let (from, to) = match way {
            Way::Undo => (&mut self.made, &mut self.undone),
            Way::Redo => (&mut self.undone, &mut self.made),
        };
        if let Some(turned) = from.pop() {
            to.push(Arc::new(Group {
                number: turned.number,
                changes: changes.into_iter().map(Arc::new).collect(),
            }));
        }
        self
    }

    /// The groups after the newest could not be turned that way.
    ///
    /// It is forgotten when it never can be, as it would be in the way of those before it: the file
    /// no longer keeps one of its edits (`EditNotKept`), or is gone with nothing unsaved, which
    /// closes it and drops its edits (`NoSuchFile`). After any other refusal, such as `ChangedSince`,
    /// it stays.
    pub fn after_the_refusal(mut self, way: Way, refusal: &Refusal) -> Groups {
        let never = matches!(
            refusal,
            Refusal::EditNotKept { .. } | Refusal::NoSuchFile { .. }
        );
        match way {
            Way::Undo if never => self.made.pop(),
            Way::Redo if never => self.undone.pop(),
            _ => None,
        };
        self
    }

    /// The groups without those that have an edit in `file`, made or undone.
    pub fn without_edits_in(mut self, file: &FilePath) -> Groups {
        let elsewhere =
            |group: &Arc<Group>| group.changes.iter().all(|change| change.file != *file);
        self.made.retain(elsewhere);
        self.undone.retain(elsewhere);
        self
    }
}
