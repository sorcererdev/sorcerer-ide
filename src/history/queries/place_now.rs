//! The `place_now` query of the history feature: the byte of a file that a person asks at, in the text as it is now.

use crate::documents::DocumentsRefusal;
use crate::documents::queries::bytes_in_file::bytes_in_file;
use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::history::internals::domain::history_refusal::HistoryRefusal;
use crate::history::main::History;
use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{FilePath, LastChange};

/// How often the place is looked for while other authors change the file.
const TRIES: usize = 3;

/// Where a person asks for the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryPlace {
    /// At the cursor, in a block of a document.
    InABlock(PlaceInBlockRequest),
    /// On a line of a file, counted from 1.
    OnALine { file: FilePath, line: usize },
}

/// A place in the text of a file as it is now, unsaved edits included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::history) struct PlaceNow {
    pub file: FilePath,
    pub text: String,
    pub is_unsaved: bool,
    /// The version of `text`, and the last change that it holds.
    pub version: Version,
    pub last_change: LastChange,
    pub byte: usize,
}

/// The `place_now` query: byte 44 of the block of `now` in version A is byte 1,030 of `fixed_clock.rs`, with the text of
/// that file.
///
/// When the file changes between the two looks the place is looked for again, three times at most, and then refused as
/// `NotReadYet`. A query changes nothing and never calls a command.
pub(in crate::history) fn place_now(
    history: &History,
    place: &HistoryPlace,
) -> Result<PlaceNow, HistoryRefusal> {
    match place {
        HistoryPlace::InABlock(request) => in_a_block(history, request),
        HistoryPlace::OnALine { file, line } => on_a_line(history, file, *line),
    }
}

fn in_a_block(
    history: &History,
    request: &PlaceInBlockRequest,
) -> Result<PlaceNow, HistoryRefusal> {
    for _ in 0..TRIES {
        let bytes = bytes_in_file(&history.documents, request)?;
        let now = file_text(&history.workspace, &bytes.file)?;
        if now.version == bytes.version {
            return Ok(PlaceNow {
                file: bytes.file,
                text: now.text,
                is_unsaved: now.unsaved,
                version: now.version,
                last_change: now.last_change,
                byte: bytes.range.start,
            });
        }
    }
    let block = request.block;
    Err(DocumentsRefusal::NotReadYet { block }.into())
}

fn on_a_line(history: &History, file: &FilePath, line: usize) -> Result<PlaceNow, HistoryRefusal> {
    let now = file_text(&history.workspace, file)?;
    let start = Text::new(&now.text).start_of_line(line);
    Ok(PlaceNow {
        byte: start.ok_or_else(|| HistoryRefusal::NoSuchLine {
            file: file.clone(),
            line,
        })?,
        file: file.clone(),
        text: now.text,
        is_unsaved: now.unsaved,
        version: now.version,
        last_change: now.last_change,
    })
}
