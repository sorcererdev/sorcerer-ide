//! The `definition_in_block` query of the documents feature: the definition around a byte of a block, for the question
//! whether to delete it.

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::finding::FindingNumber;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::bytes_in_file::bytes_in_file;
use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::kernel::hex_start::HexStart;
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
    let place = PlaceInBlockRequest {
        document: request.document.clone(),
        block: request.block,
        version: request.version.clone(),
        last_change: request.last_change,
        finding: request.finding,
        range: request.byte..request.byte,
    };
    for _ in 0..TRIES {
        let bytes = bytes_in_file(documents, &place)?;
        let asked = DefinitionAtRequest {
            file: bytes.file,
            version: bytes.version,
            byte: bytes.range.start,
        };
        match definition_at(&documents.workspace, &asked) {
            Err(Refusal::TextChanged { .. }) => {}
            found => {
                let file = asked.file;
                return Ok(found?.map(|definition| DefinitionInFile { file, definition }));
            }
        }
    }
    Err(DocumentsRefusal::NotReadYet {
        block: request.block,
    })
}
