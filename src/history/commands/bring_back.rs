//! The `bring_back` command of the history feature: puts the text of a version of a definition back in the code.

use crate::documents::DocumentsRefusal;
use crate::documents::commands::type_in_files::{TypeInFilesRequest, TypedInFiles, type_in_files};
use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::history::internals::domain::history_refusal::HistoryRefusal;
use crate::history::internals::domain::kept_version::{TextOfAVersion, VersionId};
use crate::history::internals::domain::named_parts::NamedPart;
use crate::history::internals::domain::text_that_came_back::{edits_that_make, fitted};
use crate::history::main::History;
use crate::history::queries::is_never_kept::is_never_kept;
use crate::history::queries::place_now::{HistoryPlace, PlaceNow, place_now};
use crate::history::queries::version_lines::{text_of, version_shown};
use crate::kernel::hash::Hash;
use crate::kernel::hex_start::HexStart;
use crate::workspace::{Author, FilePath, LastChanges, Refusal, TextEdit, TimeOfTheVersion};

/// How often the edits are worked out, when somebody changes the file each time.
const TIMES: usize = 3;

/// What the caller asks `bring_back` to do: put the text of `version` in place of the definition at `place`, as one step of
/// the history of that document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringBackRequest {
    /// Where the list was asked for in which the person chose the version.
    pub place: PlaceInBlockRequest,
    /// The hash of the definition's text as that list was read, which it came with.
    pub seen: Hash,
    pub version: VersionId,
}

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroughtBack {
    pub file: FilePath,
    /// The first line of the definition as it is now, counted from 1.
    pub line: usize,
    /// What was typed for it. `None` where the text was that already.
    pub typed: Option<TypedInFiles>,
}

/// The `bring_back` command: makes the definition at the place what it was in the version, as an edit of the person that is
/// not saved. One undo takes all of it back.
///
/// 1. Find the definition at the place in the text of now, wherever other edits moved it. Where it is not word for word what
///    the person had read, nothing is typed and it is refused as `ChangedSinceRead`: they chose by what they read. So no
///    definition is ever typed over that they did not read.
/// 2. Read the text of the version. The end of a definition has none, and is refused as `IsTheEnd`.
/// 3. Type the lines that are other, with the line ends of the file.
/// 4. Have the draft know that this change brought the version back. It is in the history once, as one that names that
///    version, and what was typed before it goes there first.
///
/// `fn now` with a body of ten lines, brought back to the version with one, is one edit of the lines between its braces.
///
/// The draft's lock is held from the edit until the draft knows of it, so nobody follows the edit before that. Nothing is
/// read from the store under it, and of the disk only the one file: as any edit does, this one first looks at its file
/// there, and takes in what another program did. When somebody changes the file in between it all begins again, 3
/// times at most.
pub fn bring_back(
    history: &History,
    request: &BringBackRequest,
) -> Result<BroughtBack, HistoryRefusal> {
    let mut there = still_as_read(history, request)?;
    let old = text_to_bring_back(history, request.version)?;
    for _ in 0..TIMES {
        match typed_over(history, request, &there, &old) {
            Err(DocumentsRefusal::Workspace(Refusal::TextChanged { .. })) => {
                there = still_as_read(history, request)?;
            }
            Err(refusal) => return Err(refusal.into()),
            Ok(typed) => {
                return Ok(BroughtBack {
                    line: there.first_line(),
                    file: there.now.file,
                    typed,
                });
            }
        }
    }
    Err(HistoryRefusal::ChangedSinceRead)
}

/// The definition at the place, in the text of now.
struct WhatIsThere {
    now: PlaceNow,
    part: NamedPart,
}

impl WhatIsThere {
    fn first_line(&self) -> usize {
        self.now.text[..self.part.bytes.start].matches('\n').count() + 1
    }
}

fn text_to_bring_back(history: &History, id: VersionId) -> Result<String, HistoryRefusal> {
    let version = version_shown(history, id)?;
    match text_of(history, version.id)? {
        TextOfAVersion::Text(text) => Ok(text),
        TextOfAVersion::Gone => Err(HistoryRefusal::IsTheEnd),
        TextOfAVersion::NotThere => Err(HistoryRefusal::TextNotThere),
    }
}

/// A place whose bytes are not there any more is one that has changed.
fn still_as_read(
    history: &History,
    request: &BringBackRequest,
) -> Result<WhatIsThere, HistoryRefusal> {
    let place = HistoryPlace::InABlock(request.place.clone());
    let mut now = place_now(history, &place).map_err(|refusal| match refusal {
        HistoryRefusal::Documents(DocumentsRefusal::Workspace(Refusal::TextChanged { .. })) => {
            HistoryRefusal::ChangedSinceRead
        }
        refusal => refusal,
    })?;
    if let Some(never) = is_never_kept(history, &now.file) {
        return Err(HistoryRefusal::NeverKept { why: never.text() });
    }
    let whole = history.names.in_parts(&now.file, now.text);
    let part = whole.around(now.byte).clone();
    now.text = whole.text;
    let is_as_read = Hash::of(&[now.text[part.bytes.clone()].as_bytes()]) == request.seen;
    if is_as_read {
        Ok(WhatIsThere { now, part })
    } else {
        Err(HistoryRefusal::ChangedSinceRead)
    }
}

/// Types `old` in place of what is there, unless the file has changed since that was found.
fn typed_over(
    history: &History,
    request: &BringBackRequest,
    there: &WhatIsThere,
    old: &str,
) -> Result<Option<TypedInFiles>, DocumentsRefusal> {
    let edits = edits_over(there, old);
    if edits.is_empty() {
        return Ok(None);
    }
    let file = &there.now.file;
    let request_to_type = TypeInFilesRequest {
        document: request.place.document.clone(),
        edits,
        seen: LastChanges::from([(file.clone(), there.now.last_change)]),
        author: Author::Person,
    };
    let mut draft = history.draft();
    let typed = type_in_files(&history.documents, &request_to_type)?;
    for edited in &typed.files {
        draft.was_brought_back(file.clone(), edited.number, request.version);
    }
    Ok(Some(typed))
}

fn edits_over(there: &WhatIsThere, old: &str) -> Vec<TextEdit> {
    let (now, bytes) = (&there.now, &there.part.bytes);
    let new = fitted(old, &now.text, bytes);
    let version = HexStart::parse(&now.version.to_string()).expect("it is 32 hex digits");
    let edits = edits_that_make(&new, &now.text, bytes).into_iter();
    edits
        .map(|(range, text)| TextEdit {
            file: now.file.clone(),
            version: version.clone(),
            time: TimeOfTheVersion::Holding(now.last_change),
            range,
            text,
        })
        .collect()
}
