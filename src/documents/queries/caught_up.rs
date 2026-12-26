//! The `caught_up` query of the documents feature: a document with its blocks of one file taken
//! through every change to that file so far.

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::own_changes::OwnChanges;
use crate::documents::main::Documents;
use crate::kernel::hash::Version;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{ChangeNumber, Refusal};

/// A document whose blocks of one file are caught up with it.
pub(in crate::documents) struct CaughtUp {
    pub followed: Followed,
    /// The version of the file that the blocks are caught up with. A block that nobody could take
    /// there is at another one.
    pub version: Version,
    /// The number of the last change to the file, or `None` when it was never changed.
    pub last_change: Option<ChangeNumber>,
}

impl CaughtUp {
    /// Whether it is known where `block`, one of the file's, is now.
    pub fn knows_where_it_is(&self, block: BlockNumber) -> bool {
        let block = self.followed.document.block(block);
        block.is_ok_and(|block| block.is_at(self.version))
    }
}

/// The `caught_up` query: `followed` with its blocks of `own.file` taken through every change to that
/// file which the workspace keeps and they have not passed, whoever made it. `own` says which of
/// those the request made, and where it typed.
///
/// A block goes through all of them, one after another, also those whose announcements still wait. The
/// changes that `edit_text` gives would not do: they start at the latest text of the version an edit
/// names, and with a text typed and taken out again since, the block's bytes may be elsewhere in a
/// text that is the same.
///
/// It is refused when the file cannot be read. A query changes nothing: the document it gives is
/// kept, or not, by the command that asked.
pub(in crate::documents) fn caught_up(
    documents: &Documents,
    followed: Followed,
    own: &OwnChanges,
) -> Result<CaughtUp, Refusal> {
    let request = ChangesAfterRequest {
        file: own.file.clone(),
        after: followed.document.last_change_followed(&own.file),
    };
    let after = changes_after(&documents.workspace, &request)?;
    Ok(CaughtUp {
        followed: followed.through(&after.changes, own),
        version: after.version,
        last_change: after.last_change,
    })
}
