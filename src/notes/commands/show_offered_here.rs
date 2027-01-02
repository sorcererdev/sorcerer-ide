//! The `show_offered_here` command of the notes feature: shows in the code buffer what the agent of a question offered.

use crate::documents::commands::show_offered::{OfferedShown, ShowOfferedRequest, show_offered};
use crate::documents::{
    BlockListed, BlockNumber, DocumentName, DocumentsRefusal, Offered, RoleKind,
};
use crate::notes::commands::open_blocks::list_now;
use crate::notes::internals::domain::list::NotesList;
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;

/// The `show_offered_here` command: shows in the document `main` what was offered for the block `number` of the notes, a
/// question or a task, or for what that block is the answer to (see `show_offered`). The notes stay as they are, and so does
/// the offer: it can be shown again.
///
/// The task of block 1 has an answer, block 3, and its agent offered `now`. Both 1 and 3 show `now`. A block for which nothing
/// was offered is refused as `NothingOffered`.
pub fn show_offered_here(notes: &Notes, number: BlockNumber) -> Result<OfferedShown, NotesRefusal> {
    let offered = offered_for(&list_now(notes)?, number)?;
    let request = ShowOfferedRequest {
        document: DocumentName::main(),
        offered,
    };
    Ok(show_offered(&notes.documents, &request)?)
}

fn offered_for(list: &NotesList, number: BlockNumber) -> Result<Vec<Offered>, NotesRefusal> {
    let named = list
        .block(number)
        .ok_or(DocumentsRefusal::NoSuchBlock { block: number })?;
    let asked = match kind_of(named) {
        Some(RoleKind::Answer { of: Some(asked) }) => list.block(*asked).and_then(kind_of),
        kind => kind,
    };
    match asked {
        Some(RoleKind::Question(asking) | RoleKind::Task(asking)) if !asking.offered.is_empty() => {
            Ok(asking.offered.clone())
        }
        _ => Err(NotesRefusal::NothingOffered),
    }
}

fn kind_of(block: &BlockListed) -> Option<&RoleKind> {
    block.role.as_ref().map(|role| &role.kind)
}
