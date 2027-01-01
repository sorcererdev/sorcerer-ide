//! Blocks whose text is kept as it is, as a question is that was sent: what is not typed in them, and what no undo changes.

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

    /// Whether a turn of `group` would change or take out what is kept: it holds what was typed in such a block, or the
    /// making of it.
    ///
    /// A person wrote `which clock?` and sent it. The next undo leaves that question and takes back what was done before it.
    /// To have a question away there is `space x`, and that is a step that an undo turns like any other.
    pub fn keeps_what_was_done_in(&self, group: &Group) -> bool {
        match group.step {
            Step::Typed => {
                let mut changes = group.changes.iter();
                changes.any(|change| self.keeps_the_text_of(&change.file))
            }
            Step::Made => {
                let mut made = group.away.brought.iter();
                made.any(|number| self.may_be_typed_in(*number).is_err())
            }
            Step::TookOut | Step::Deleted | Step::PutBack | Step::Moved(_) | Step::ByAnAgent(_) => {
                false
            }
        }
    }

    fn keeps_the_text_of(&self, file: &FilePath) -> bool {
        self.shown_and_away_of(file).any(Block::is_kept_as_it_is)
    }
}
