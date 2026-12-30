//! A document while its blocks are taken through changes that a request made or found, ahead of the
//! announcements.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::workspace::{ChangeMade, FilePath};

use super::block::BlockNumber;
use super::block_change::BlockChange;
use super::document::Document;
use super::groups::TypedChange;
use super::own_changes::{BlockBytes, EditOfABlock, OwnChanges, WhoseText};
use super::stretch::{TypedIn, overlap};

/// A document whose blocks were taken through some changes, and what those did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Followed {
    pub document: Document,
    /// What each change did to each block that it moved, in order. The same is told once more when the
    /// change is announced, for whoever did not make the request.
    pub changes: Vec<BlockChange>,
    /// The request's own changes among them.
    pub typed: Vec<TypedChange>,
    /// The edits of each of `typed`, in the same order.
    edits_typed: Vec<Vec<EditOfABlock>>,
}

impl Followed {
    /// `document` before it is taken through any change.
    pub fn starting_with(document: Document) -> Followed {
        Followed {
            document,
            changes: Vec::new(),
            typed: Vec::new(),
            edits_typed: Vec::new(),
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
        let shown = self.document.bytes_of_blocks(&own.file, change.old);
        let edits = whose.block_by_block(&change.edits, &shown);
        self.document = self.document.having_changed(&own.file, change.new);
        self.typed.push(TypedChange {
            file: own.file.clone(),
            number: change.number,
            held_before: self.document.bytes_of_shown_and_away(&own.file, change.old),
            typed_in: whose.typed_in(),
        });
        self.edits_typed.push(edits.clone());
        let cut = ChangeMade {
            edits: edits.iter().map(|edit| edit.edit.clone()).collect(),
            ..change.clone()
        };
        self.through_one(&cut, &edits, own)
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

    /// The blocks that had the texts which the request's own changes brought or took, for each text that no shown
    /// block had. `shown_next` are blocks that were away during the changes and are shown after them.
    ///
    /// Block 2 stayed away in the undo before, as it was blank. This undo changes its text, which nobody
    /// sees, so it is named. With the `impl` shown around it nothing is named: the change is seen there. A text that
    /// is in no block at all is named by the blocks it was typed in at first. A block that is lost does not show its
    /// text, so it is named too.
    pub fn changed_unseen(&self, shown_next: &[BlockNumber]) -> BTreeSet<BlockNumber> {
        let is_seen = |block| self.is_seen(block, shown_next);
        let unseen = self.texts_unseen(shown_next);
        unseen
            .flat_map(|(change, text)| text.whose(&change.typed_in, is_seen))
            .collect()
    }

    /// The files in which the request's own changes brought or took a text that no shown block had, in the same way.
    /// It names what `changed_unseen` cannot: a text that was typed in no block, and lay in none.
    pub fn files_changed_unseen(&self, shown_next: &[BlockNumber]) -> BTreeSet<FilePath> {
        let unseen = self.texts_unseen(shown_next);
        unseen.map(|(change, _)| change.file.clone()).collect()
    }

    /// Each text that the request's own changes brought or took and that no shown block had, with its change.
    fn texts_unseen<'a>(
        &'a self,
        shown_next: &'a [BlockNumber],
    ) -> impl Iterator<Item = (&'a TypedChange, TextInBlocks)> {
        let is_away = |block: BlockNumber| self.document.block(block).is_err();
        let typed = self.typed.iter().zip(&self.edits_typed);
        typed.flat_map(move |(change, edits)| {
            let texts = edits
                .iter()
                .map(move |edit| edit.blocks_with_its_text(&change.held_before, is_away));
            texts
                .filter(|text| !text.is_seen(|block| self.is_seen(block, shown_next)))
                .map(move |text| (change, text))
        })
    }

    fn is_seen(&self, block: BlockNumber, shown_next: &[BlockNumber]) -> bool {
        let shown = self.document.block(block);
        let is_in_the_text = shown.is_ok_and(|block| block.bytes().is_some());
        is_in_the_text || shown_next.contains(&block)
    }
}

/// A text that an edit took or brought, and the blocks that had some of it or have it now.
struct TextInBlocks {
    bytes: Range<usize>,
    blocks: Vec<BlockBytes>,
}

impl TextInBlocks {
    /// Whether the blocks that `is_seen` names have all of the text between them.
    fn is_seen(&self, is_seen: impl Fn(BlockNumber) -> bool) -> bool {
        let mut seen: Vec<&Range<usize>> = self
            .blocks
            .iter()
            .filter(|held| is_seen(held.block))
            .map(|held| &held.bytes)
            .collect();
        seen.sort_by_key(|bytes| bytes.start);
        let up_to = seen.into_iter().fold(self.bytes.start, |up_to, bytes| {
            if bytes.start <= up_to {
                up_to.max(bytes.end)
            } else {
                up_to
            }
        });
        up_to >= self.bytes.end
    }

    /// The blocks nobody sees that have some of the text, or those that it was `typed_in` when no such block
    /// has any. A shown block may have the rest of it. One that it was typed in may be shown too, and end above it now.
    fn whose(
        self,
        typed_in: &BTreeSet<BlockNumber>,
        is_seen: impl Fn(BlockNumber) -> bool,
    ) -> BTreeSet<BlockNumber> {
        let have_some = self.blocks.into_iter().map(|held| held.block);
        let unseen: BTreeSet<_> = have_some.filter(|block| !is_seen(*block)).collect();
        if unseen.is_empty() {
            typed_in.clone()
        } else {
            unseen
        }
    }
}

impl EditOfABlock {
    /// The text that this edit took out of `held`, the bytes of the blocks just before it, or brought back. One that
    /// comes back is all in each block that it goes into: the shown one, and those away that had it. A shown block that
    /// had it before does not have it now when the place is no longer in it.
    fn blocks_with_its_text(
        &self,
        held: &[BlockBytes],
        is_away: impl Fn(BlockNumber) -> bool,
    ) -> TextInBlocks {
        if let Edit::Moved { bytes, .. } = &self.edit {
            let had_it = self.where_it_lay.iter();
            let away =
                had_it.filter(|(block, lay)| **lay == TypedIn::ThisStretch && is_away(**block));
            let goes_into = away.map(|(block, _)| *block).chain(self.block);
            let blocks = goes_into.map(|block| BlockBytes {
                block,
                bytes: bytes.clone(),
            });
            return TextInBlocks {
                bytes: bytes.clone(),
                blocks: blocks.collect(),
            };
        }
        let bytes = self.edit.replaced();
        let blocks = held.iter().filter(|held| overlap(&held.bytes, &bytes));
        TextInBlocks {
            blocks: blocks.cloned().collect(),
            bytes,
        }
    }
}
