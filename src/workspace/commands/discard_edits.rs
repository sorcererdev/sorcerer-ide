//! The `discard_edits` command of the workspace feature: drops a file's unsaved edits and takes
//! the disk's text.

use crate::kernel::diff::diff;
use crate::kernel::kept::Kept;
use crate::kernel::text::Text;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    OnDisk, refuse_another_spelling, text_on_the_disk, tree_of,
};

/// What the caller asks `discard_edits` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardEditsRequest {
    pub file: FilePath,
    pub author: Author,
}

/// The `discard_edits` command: the disk's text replaces the text held, as one diffed step by
/// the author, and the file has nothing unsaved.
///
/// - A path that is not the file's own spelling: refused (see `refuse_another_spelling`).
/// - A file that is not open: nothing to do, no events.
/// - A file gone from the disk: closed, and refused as `NoSuchFile`.
/// - A disk that is not UTF-8: refused as `NotUtf8`, the file kept as it is.
/// - Otherwise one `FileChanged` from the version held to the disk's, or no event when they are
///   the same text.
///
/// With `now` of version A commented, and the disk rewritten as version D, the file becomes D and
/// the event runs from the commented version to D. The step is a guess, so an id read before it
/// must be read again.
pub fn discard_edits(
    workspace: &Workspace,
    request: &DiscardEditsRequest,
) -> Result<Vec<Event>, Refusal> {
    workspace.open.change(|open| {
        refuse_another_spelling(workspace, &request.file)?;
        let Some(held) = open.get(&request.file) else {
            return Ok((open.clone(), Ok(Vec::new())));
        };
        Ok(match text_on_the_disk(workspace, &request.file)? {
            OnDisk::Text(text) => file_taking_the_disk(workspace, open, held, text, request),
            OnDisk::NotText => (
                open.clone(),
                Err(Refusal::NotUtf8 {
                    file: request.file.clone(),
                }),
            ),
            OnDisk::Nothing => (
                open.without(&request.file),
                Err(Refusal::NoSuchFile {
                    file: request.file.clone(),
                }),
            ),
        })
    })
}

/// The open files with `held` changed to the disk's text, and the events.
fn file_taking_the_disk(
    workspace: &Workspace,
    open: &OpenFiles,
    held: &OpenFile,
    disk_text: Text,
    request: &DiscardEditsRequest,
) -> (OpenFiles, Result<Vec<Event>, Refusal>) {
    if disk_text.version() == held.text.version() {
        let file = OpenFile {
            disk: Some(disk_text.version()),
            ..held.clone()
        };
        return (open.with(&request.file, file), Ok(Vec::new()));
    }
    let change = diff(&held.text, &disk_text);
    let applied =
        Kept::of_change(&held.text, &change).expect("a diff of the text applies to the text");
    let tree = tree_of(workspace, &request.file, &applied.text);
    let changed = held.changed(applied, tree, request.author).file;
    let file = OpenFile {
        disk: Some(changed.text.version()),
        ..changed
    };
    let event = Event::FileChanged {
        file: request.file.clone(),
        old: held.text.version(),
        new: file.text.version(),
        author: request.author,
    };
    (open.with(&request.file, file), Ok(vec![event]))
}
