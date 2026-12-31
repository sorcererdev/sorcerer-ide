//! The `note_cursor` command of the documents feature: notes which block the cursor of a window is in.

use crate::documents::internals::domain::cursors::{CursorOfAWindow, WindowNumber};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;

/// The `note_cursor` command: the cursor of `window`, which shows `document`, is at `cursor`. The one use of it is that
/// `remove_blocks` does not take that block out for an agent. Nothing is told of it, and nothing kept in the store.
///
/// A number of a block that is not shown any more is noted all the same: the window has not heard of it yet, and tells of
/// the next one once it has. A window that `open_window` was not called for with this document is refused as
/// `NotShownThere`.
///
/// With the cursor of a window in block 2, `remove_blocks` of 1 and 2 takes out block 1 and refuses block 2 as
/// `PersonIsIn`.
pub fn note_cursor(
    documents: &Documents,
    document: &DocumentName,
    window: WindowNumber,
    cursor: CursorOfAWindow,
) -> Result<(), DocumentsRefusal> {
    documents.held.note_cursor(window, document, cursor)
}
