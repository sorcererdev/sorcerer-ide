//! Blocks whose text is kept as it is, as a question is that was sent: what is not typed in them, and what no undo changes.

use std::sync::Arc;

use crate::workspace::FilePath;

use super::block::{Block, BlockNumber};
use super::document::Document;
use super::groups::{Group, Step};
use super::refusal::DocumentsRefusal;

impl Block {
    /// Whether its role says that nobody types in it. A block with no role is code.
    fn is_kept_as_it_is(&self) -> bool {
        self.role().is_some_and(|role| role.kind.is_kept_as_it_is())
    }
}

impl Document {
    /// The refusal `KeptAsItIs` where nobody types in the block `number`.
    pub fn may_be_typed_in(&self, number: BlockNumber) -> Result<(), DocumentsRefusal> {
        match self.shown_or_away(number) {
            Some(block) if block.is_kept_as_it_is() => {
                Err(DocumentsRefusal::KeptAsItIs { block: number })
            }
            _ => Ok(()),
        }
    }

    /// `group` without what was typed in a text that is kept as it is, which no undo and no redo changes. `None` where
    /// nothing else was done in it, or where it is the making of such a block.
    ///
    /// A person wrote `which clock?` and sent it. The next undo leaves that question and takes back what was done before it.
    /// To have a question away there is `space x`, and that is a step that an undo turns like any other. Where they had taken a
    /// part of a text out too, in the same step, that part comes back.
    pub fn what_can_be_turned_of(&self, group: &Arc<Group>) -> Option<Arc<Group>> {
        match group.step {
            Step::Typed => self.without_what_was_typed_in_the_kept(group),
            Step::Made => {
                let mut made = group.away.brought.iter();
                let is_kept = made.any(|number| self.may_be_typed_in(*number).is_err());
                (!is_kept).then(|| Arc::clone(group))
            }
            Step::TookOut
            | Step::ShowedOffered
            | Step::Deleted
            | Step::PutBack
            | Step::Moved(_)
            | Step::ByAnAgent(_) => Some(Arc::clone(group)),
        }
    }

    fn without_what_was_typed_in_the_kept(&self, group: &Arc<Group>) -> Option<Arc<Group>> {
        let changes = group.changes.iter();
        let left = changes.filter(|change| !self.keeps_the_text_of(&change.file));
        let left: Vec<_> = left.cloned().collect();
        if left.len() == group.changes.len() {
            return Some(Arc::clone(group));
        }
        let changes = Some(left).filter(|left| !left.is_empty())?;
        Some(Arc::new(Group {
            changes,
            ..Group::clone(group)
        }))
    }

    fn keeps_the_text_of(&self, file: &FilePath) -> bool {
        self.shown_and_away_of(file).any(Block::is_kept_as_it_is)
    }
}
