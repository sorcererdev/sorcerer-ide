//! A document while its blocks are taken through changes that a request made or found, ahead of the
//! announcements.

use crate::workspace::ChangeMade;

use super::block_change::BlockChange;
use super::document::Document;
use super::groups::TypedChange;
use super::own_changes::{BlockBytes, EditOfABlock, OwnChanges, WhoseText};

/// A document whose blocks were taken through some changes, and what those did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Followed {
    pub document: Document,
    /// What each change did to each block that it moved, in order. The same is told once more when the
    /// change is announced, for whoever did not make the request.
    pub changes: Vec<BlockChange>,
    /// The request's own changes among them.
    pub typed: Vec<TypedChange>,
}

impl Followed {
    /// `document` before it is taken through any change.
    pub fn starting_with(document: Document) -> Followed {
        Followed {
            document,
            changes: Vec::new(),
            typed: Vec::new(),
        }
    }

    /// This, with `changes` told next, which the blocks went through before.
    pub fn telling(mut self, changes: Vec<BlockChange>) -> Followed {
        self.changes.extend(changes);
        self
    }

    /// This, with the blocks of `own.file` taken through `changes` to it, one after another, those
    /// that a block has passed left out. A change that is not in `own` is somebody else's.
    ///
    /// An agent renames `at`, and `(` is typed in `now` before that is followed: the block of `now`
    /// goes through the rename, with no edits, and then through the key, with one.
    pub fn through<'a>(
        self,
        changes: impl IntoIterator<Item = &'a ChangeMade>,
        own: &OwnChanges,
    ) -> Followed {
        changes.into_iter().fold(self, |followed, change| {
            match own.by_number.get(&change.number) {
                Some(whose) => followed.through_its_own(change, whose, own),
                None => followed.through_one(change, &[], own),
            }
        })
    }

    fn through_its_own(
        mut self,
        change: &ChangeMade,
        whose: &WhoseText,
        own: &OwnChanges,
    ) -> Followed {
        self.typed.push(TypedChange {
            file: own.file.clone(),
            number: change.number,
            held_before: self.bytes_before(change, whose),
        });
        let edits = whose.block_by_block(&change.edits);
        let cut = ChangeMade {
            edits: edits.iter().map(|edit| edit.edit.clone()).collect(),
            ..change.clone()
        };
        self.through_one(&cut, &edits, own)
    }

    /// The bytes of the blocks typed in, in the text that the change starts from.
    fn bytes_before(&self, change: &ChangeMade, whose: &WhoseText) -> Vec<BlockBytes> {
        let blocks = whose.blocks().into_iter();
        let held = blocks.filter_map(|number| {
            let block = self.document.block(number).ok()?;
            Some(BlockBytes {
                block: number,
                bytes: block.bytes_at(change.old)?,
            })
        });
        held.collect()
    }

    fn through_one(
        mut self,
        change: &ChangeMade,
        edits: &[EditOfABlock],
        own: &OwnChanges,
    ) -> Followed {
        let (document, moved) = self.document.through(&own.file, change, edits);
        self.changes.extend(moved);
        Followed { document, ..self }
    }
}
