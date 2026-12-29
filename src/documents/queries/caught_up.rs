//! The `caught_up` query of the documents feature: a document with its blocks of one file taken
//! through every change to that file so far.

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::own_changes::OwnChanges;
use crate::documents::main::Documents;
use crate::kernel::hash::Version;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{FilePath, LastChange, Refusal};

/// A document whose blocks of one file are caught up with it.
pub(in crate::documents) struct CaughtUp {
    pub document: Document,
    /// The version of the file that the blocks are caught up with. A block that nobody could take
    /// there is at another one.
    pub version: Version,
    /// The last change to the file, or none yet when it was never changed.
    pub last_change: LastChange,
}

impl CaughtUp {
    /// Whether it is known where the bytes of `block`, one of the file's, are now. Those of a block that a
    /// finding took out are where that finding put them, so its number may still be typed in.
    pub fn knows_where_it_is(&self, block: BlockNumber) -> bool {
        match self.document.block(block) {
            Ok(block) => block.is_at(self.version),
            Err(_) => self.document.block_or_one_that_went(block).is_ok(),
        }
    }
}

/// The `caught_up` query: `document` with its blocks of `file` taken through every change to that
/// file which the workspace keeps and they have not passed, each as somebody else's.
///
/// A block goes through all of them, one after another, also those whose announcements still wait. The
/// changes that `edit_text` gives would not do: they start at the latest text of the version an edit
/// names, and with a text typed and taken out again since, the block's bytes may be elsewhere in a
/// text that is the same.
///
/// It is asked before a request changes files, and never after: it is refused when the file cannot be
/// read, and another author may have moved it by then. What the request itself changed is followed
/// from what the workspace's command gave. A query changes nothing: the document it gives is kept, or
/// not, by the command that asked.
///
/// A file that was set aside when it went from the disk is not refused, there again or not: the blocks are
/// caught up with it as it was held, and the edit that follows finds out.
pub(in crate::documents) fn caught_up(
    documents: &Documents,
    document: Document,
    file: &FilePath,
) -> Result<CaughtUp, Refusal> {
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: document.last_change_followed(file),
    };
    let after = changes_after(&documents.workspace, &request)?;
    let nobodys_here = OwnChanges::none(file.clone());
    let followed = Followed::starting_with(document).through(&after.changes, &nobodys_here);
    Ok(CaughtUp {
        document: followed.document,
        version: after.version,
        last_change: after.last_change,
    })
}
