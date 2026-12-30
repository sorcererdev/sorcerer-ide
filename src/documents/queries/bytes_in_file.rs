//! The `bytes_in_file` query of the documents feature: where some bytes of a block are in its file now, for the queries
//! that ask what is there.

use std::ops::Range;

use crate::documents::internals::domain::block::Block;
use crate::documents::internals::domain::block_text_edit::BlockTextEdit;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::stretch::{TypedIn, through_edit};
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::kernel::hash::Version;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{FilePath, Refusal};

/// Bytes of a file, in its text of one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::documents) struct BytesInFile {
    pub file: FilePath,
    pub version: Version,
    pub range: Range<usize>,
}

/// The `bytes_in_file` query: the bytes that `request` names, in the file as it is now.
///
/// Byte 44 of the block of `now` in version A is byte 1,030 of the file. It is taken there as a typed edit is, and refused
/// as one is when its bytes are not there any more. A query changes nothing.
pub(in crate::documents) fn bytes_in_file(
    documents: &Documents,
    request: &PlaceInBlockRequest,
) -> Result<BytesInFile, DocumentsRefusal> {
    documents.held.read(&request.document, |document| {
        let block = document.block(request.block)?;
        let file = block.file().clone();
        let (version, range) = if block.is_a_whole_file() {
            in_a_whole_file(documents, block, request)?
        } else {
            in_a_stretch(documents, document, block, request)?
        };
        Ok(BytesInFile {
            file,
            version,
            range,
        })
    })
}

/// The file's version now, and the bytes in it, for a block of less than a file: those that an edit typed there with no
/// text would take out. They may be in two blocks by now, which touch each other then.
fn in_a_stretch(
    documents: &Documents,
    document: &Document,
    block: &Block,
    request: &PlaceInBlockRequest,
) -> Result<(Version, Range<usize>), DocumentsRefusal> {
    let not_shown = DocumentsRefusal::BlockNotShown {
        block: request.block,
    };
    let caught_up = caught_up(documents, document.clone(), block.file())?;
    if !caught_up.knows_where_it_is(request.block) {
        return Err(not_shown);
    }
    let nothing_typed = BlockTextEdit {
        block: request.block,
        version: request.version.clone(),
        last_change: request.last_change,
        finding: request.finding,
        range: request.range.clone(),
        text: String::new(),
    };
    let landed = caught_up.document.in_the_files(&[nothing_typed])?;
    let (Some(first), Some(last)) = (landed.first(), landed.last()) else {
        return Err(not_shown);
    };
    let range = first.edit.range.start..last.edit.range.end;
    Ok((caught_up.version, range))
}

/// The same for a block of a whole file, whose bytes are those of the file. It remembers no changes, but the
/// workspace does.
fn in_a_whole_file(
    documents: &Documents,
    block: &Block,
    request: &PlaceInBlockRequest,
) -> Result<(Version, Range<usize>), DocumentsRefusal> {
    let asked = ChangesAfterRequest {
        file: block.file().clone(),
        after: request.last_change,
    };
    let after = changes_after(&documents.workspace, &asked)?;
    let named = after.changes.first().map_or(after.version, |next| next.old);
    if !request.version.fits(&named.hash()) {
        let file = asked.file;
        return Err(Refusal::TextChanged { file }.into());
    }
    let edits = after.changes.iter().flat_map(|change| &change.edits);
    let place = edits.fold(request.range.clone(), |place, edit| {
        through_edit(&place, edit, TypedIn::Elsewhere).0
    });
    Ok((after.version, place))
}
