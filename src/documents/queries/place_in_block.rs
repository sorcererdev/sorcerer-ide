//! The `place_in_block` query of the documents feature: the file, the lines and the definition that a cursor or a
//! selection in a block is in, for a task that is given there.

use std::ops::Range;

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::finding::FindingNumber;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::bytes_in_file::{BytesInFile, bytes_in_file};
use crate::kernel::hex_start::HexStart;
use crate::kernel::text::Text;
use crate::workspace::main::Workspace;
use crate::workspace::queries::definition_at::{DefinitionAtRequest, definition_at};
use crate::workspace::queries::definitions_holding::{
    DefinitionsHoldingRequest, definitions_holding,
};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Definition, FilePath, LastChange, Refusal};

/// How often the place is looked for while other authors change the file.
const TRIES: usize = 3;

/// What the caller asks `place_in_block` for: what is at `range` of the text of `block`. The text is named as a typed edit
/// names it (see `BlockTextEdit`): by the file's `version`, its `last_change` and the `finding`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceInBlockRequest {
    pub document: DocumentName,
    pub block: BlockNumber,
    pub version: HexStart,
    pub last_change: LastChange,
    pub finding: FindingNumber,
    /// The bytes that are selected, counted from the block's first byte. It is empty for the cursor alone.
    pub range: Range<usize>,
}

/// A place in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceInFile {
    pub file: FilePath,
    /// The first and last line, counted from 1: those that are selected. For the cursor alone they are those of the
    /// definition, or the line that it is on when there is none.
    pub lines: (usize, usize),
    /// The smallest definition around the place. `None` when there is none, and when the file does not parse.
    pub definition: Option<Definition>,
}

/// The `place_in_block` query: where a cursor or a selection in a block is, in the file as it is now.
///
/// In the block of `now` in version A, the cursor at byte 44 is in `fn now`, on lines 35 to 37. With lines 36 and 37
/// selected it is `fn now` too, on those two. A selection of lines 31 to 35 is in no definition.
///
/// The place is taken to the file as a typed edit is, and refused as one is when it is not there any more. When the file
/// changes meanwhile it is looked for again, three times at most, and then refused as `NotReadYet`: the caller asks once
/// more. A query changes nothing.
pub fn place_in_block(
    documents: &Documents,
    request: &PlaceInBlockRequest,
) -> Result<PlaceInFile, DocumentsRefusal> {
    for _ in 0..TRIES {
        let bytes = bytes_in_file(documents, request)?;
        match place_of(&documents.workspace, bytes) {
            Err(Refusal::TextChanged { .. }) => {}
            found => return Ok(found?),
        }
    }
    Err(DocumentsRefusal::NotReadYet {
        block: request.block,
    })
}

/// The place of `bytes`. It is refused as `TextChanged` when the file has another version by now.
fn place_of(workspace: &Workspace, bytes: BytesInFile) -> Result<PlaceInFile, Refusal> {
    let own_lines = lines_of(workspace, &bytes)?;
    let is_selection = !bytes.range.is_empty();
    let definition = if is_selection {
        definition_holding(workspace, &bytes, own_lines)
    } else {
        definition_around(workspace, &bytes)
    };
    let definition = match definition {
        Err(Refusal::NotParsing { .. }) => None,
        found => found?,
    };
    let lines = match &definition {
        Some(definition) if !is_selection => definition.lines,
        _ => own_lines,
    };
    Ok(PlaceInFile {
        file: bytes.file,
        lines,
        definition,
    })
}

/// The first and last line that have a byte of `bytes`. A selection that ends with a line end does not reach the next line.
fn lines_of(workspace: &Workspace, bytes: &BytesInFile) -> Result<(usize, usize), Refusal> {
    let file = || bytes.file.clone();
    let now = file_text(workspace, &bytes.file)?;
    if now.version != bytes.version {
        return Err(Refusal::TextChanged { file: file() });
    }
    let text = Text::new(&now.text);
    let selected = text
        .slice(bytes.range.clone())
        .map_err(|_| Refusal::NoSuchRange { file: file() })?;
    let first = text
        .line_column(bytes.range.start)
        .map_err(|_| Refusal::NoSuchRange { file: file() })?
        .line;
    let more = selected.strip_suffix('\n').unwrap_or(&selected);
    Ok((first, first + more.matches('\n').count()))
}

fn definition_holding(
    workspace: &Workspace,
    bytes: &BytesInFile,
    lines: (usize, usize),
) -> Result<Option<Definition>, Refusal> {
    let request = DefinitionsHoldingRequest {
        file: bytes.file.clone(),
        version: bytes.version,
        lines: vec![lines],
    };
    let mut found = definitions_holding(workspace, &request)?;
    Ok(found.pop().flatten())
}

fn definition_around(
    workspace: &Workspace,
    bytes: &BytesInFile,
) -> Result<Option<Definition>, Refusal> {
    let request = DefinitionAtRequest {
        file: bytes.file.clone(),
        version: bytes.version,
        byte: bytes.range.start,
    };
    definition_at(workspace, &request)
}
