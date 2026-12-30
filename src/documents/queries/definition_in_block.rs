//! The `definition_in_block` query of the documents feature: the definition around a byte of a block, for the question
//! whether to delete it.

use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::block_text_edit::BlockTextEdit;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::finding::FindingNumber;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::stretch::{TypedIn, through_edit};
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::kernel::hash::Version;
use crate::kernel::hex_start::HexStart;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::definition_at::{DefinitionAtRequest, definition_at};
use crate::workspace::{Definition, FilePath, LastChange, Refusal};

/// How often the place is looked for while other authors change the file.
const TRIES: usize = 3;

/// What the caller asks `definition_in_block` for: what is around `byte` of the text of `block`. The text is named
/// as a typed edit names it (see `BlockTextEdit`): by the file's `version`, its `last_change` and the `finding`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionInBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub version: HexStart,
    pub last_change: LastChange,
    pub finding: FindingNumber,
    /// Counted from the block's first byte.
    pub byte: usize,
}

/// A definition, and the file it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionInFile {
    pub file: FilePath,
    pub definition: Definition,
}

/// The `definition_in_block` query: the smallest definition around a byte of a block, or `None` when there is none.
///
/// Byte 44 of the block of `now` in version A, in `self.time`, is byte 1,030 of the file, and in `fn now` on lines 35
/// to 37. The definition may be larger than the block: in a block of `self.time` alone it is `fn now` too.
///
/// 1. Take the byte from the block's text that the caller had to the file as it is now, as a typed edit is taken.
/// 2. Look for the definition there. When the file has changed between the two, begin again, three times at most, and
///    then it is refused as `NotReadYet`: the caller asks once more.
///
/// It is refused as a typed edit is when the place is not there any more, and as `NotParsing` when the file does not
/// parse. A query changes nothing.
pub fn definition_in_block(
    documents: &Documents,
    request: &DefinitionInBlockRequest,
) -> Result<Option<DefinitionInFile>, DocumentsRefusal> {
    for _ in 0..TRIES {
        let place = documents.held.read(&request.document, |document| {
            place_in_the_file(documents, document, request)
        })?;
        match definition_at(&documents.workspace, &place) {
            Err(Refusal::TextChanged { .. }) => {}
            found => {
                let file = place.file;
                return Ok(found?.map(|definition| DefinitionInFile { file, definition }));
            }
        }
    }
    Err(DocumentsRefusal::NotReadYet {
        block: request.block,
    })
}

/// Where the byte is in the file as it is now.
fn place_in_the_file(
    documents: &Documents,
    document: &Document,
    request: &DefinitionInBlockRequest,
) -> Result<DefinitionAtRequest, DocumentsRefusal> {
    let block = document.block(request.block)?;
    let file = block.file().clone();
    let (version, byte) = if block.is_a_whole_file() {
        place_in_a_whole_file(documents, block, request)?
    } else {
        place_in_a_stretch(documents, document, block, request)?
    };
    Ok(DefinitionAtRequest {
        file,
        version,
        byte,
    })
}

/// The file's version now, and the byte in it, for a block of less than a file: where an empty edit typed there lands.
fn place_in_a_stretch(
    documents: &Documents,
    document: &Document,
    block: &Block,
    request: &DefinitionInBlockRequest,
) -> Result<(Version, usize), DocumentsRefusal> {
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
        range: request.byte..request.byte,
        text: String::new(),
    };
    let landed = caught_up.document.in_the_files(&[nothing_typed])?;
    let landed = landed.first().ok_or(not_shown)?;
    Ok((caught_up.version, landed.edit.range.start))
}

/// The same for a block of a whole file, whose bytes are those of the file. It remembers no changes, but the
/// workspace does.
fn place_in_a_whole_file(
    documents: &Documents,
    block: &Block,
    request: &DefinitionInBlockRequest,
) -> Result<(Version, usize), DocumentsRefusal> {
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
    let place = edits.fold(request.byte..request.byte, |place, edit| {
        through_edit(&place, edit, TypedIn::Elsewhere).0
    });
    Ok((after.version, place.start))
}
