//! The `what_is_seen` query of the notes feature: all that the person has in the editor, as one text for an agent.

use std::collections::BTreeSet;

use crate::documents::queries::document_text::document_text;
use crate::documents::{BlockNow, BlockNumber, DocumentName, DocumentsRefusal};
use crate::notes::internals::domain::places::notes_document;
use crate::notes::internals::domain::seen::Seen;
use crate::notes::main::Notes;
use crate::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use crate::workspace::{FilePath, ToGit};

/// The `what_is_seen` query: the notes and the code buffer, as the person has them now: the text of a closed block and what is
/// not saved too. The block `asked_in` is said to be the one that the agent is asked or given. It is `None` for what was asked
/// in the code. [`Seen::text`] says how it is written, and what goes where it would be more than 256 KiB.
///
/// Code of a file that Git ignores is not in it, nor is any where Git's rules cannot be told: no agent is told of such a
/// file. An empty list is left out, and so is one that nobody opened. With nothing at all to tell the text is empty.
///
/// A query changes nothing and never calls a command. It takes no lock of the notes: the commands that call it have that.
pub fn what_is_seen(notes: &Notes, asked_in: Option<BlockNumber>) -> String {
    // A list is refused where nobody opened it, or as the core ends.
    let of_the_notes = blocks_of(notes, notes_document()).unwrap_or_default();
    let of_the_code = blocks_of(notes, Ok(DocumentName::main())).unwrap_or_default();
    let all = of_the_notes.iter().chain(&of_the_code);
    let kept = files_that_git_keeps(notes, all.map(|block| block.file.clone()).collect());
    let seen = Seen::of(&of_the_notes, &of_the_code, asked_in, |file| {
        kept.contains(file)
    });
    seen.text()
}

fn blocks_of(
    notes: &Notes,
    document: Result<DocumentName, DocumentsRefusal>,
) -> Result<Vec<BlockNow>, DocumentsRefusal> {
    Ok(document_text(&notes.documents, &document?)?.blocks)
}

/// Git's rules are asked once for each file, and not for those of the notes, which are the editor's own.
fn files_that_git_keeps(notes: &Notes, files: BTreeSet<FilePath>) -> BTreeSet<FilePath> {
    let is_kept = |file: &FilePath| {
        !file.is_the_editors_own() && by_the_rules_of_git(&notes.workspace, file) == Ok(ToGit::Kept)
    };
    files.into_iter().filter(is_kept).collect()
}
