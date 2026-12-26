//! The `discard_edits` command of the workspace feature: drops a file's unsaved edits and takes
//! the disk's text, or drops a file that was never saved.

use crate::kernel::text::Text;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    OnDisk, file_taking_in, refuse_another_spelling, text_on_the_disk,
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
/// - A new file, made here and never saved: closed, with one `FileDeleted`. The disk is not looked
///   at, so this always works, even when another file has appeared at the path.
/// - A path that is not the file's own spelling: refused (see `refuse_another_spelling`).
/// - A file that is not open: nothing to do, no events.
/// - A file gone from the disk: closed, and refused as `NoSuchFile`.
/// - A disk that is not UTF-8: refused as `NotUtf8`, the file kept as it is. A folder at the path
///   is refused too, in the same way.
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
        let (open, discarded) = without_the_edits(workspace, open, request)?;
        if let Ok(events) = &discarded {
            workspace.announcements.announce(events);
        }
        Ok((open, discarded))
    })
}

/// The open files without the file's unsaved edits, and the events or why there are none. An
/// `Err` around both leaves the open files as they were.
fn without_the_edits(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &DiscardEditsRequest,
) -> Result<(OpenFiles, Result<Vec<Event>, Refusal>), Refusal> {
    let held = open.get(&request.file);
    if let Some(new) = held.filter(|held| held.not_there_yet()) {
        return Ok(new_file_dropped(open, new, request));
    }
    refuse_another_spelling(workspace, &request.file)?;
    let Some(held) = held else {
        return Ok((open.clone(), Ok(Vec::new())));
    };
    Ok(match text_on_the_disk(workspace, &request.file)? {
        OnDisk::Text(text) => file_with_the_disks_text(workspace, open, held, &text, request),
        OnDisk::NotText => (
            open.clone(),
            Err(Refusal::NotUtf8 {
                file: request.file.clone(),
            }),
        ),
        OnDisk::Folder => (open.clone(), Err(Refusal::a_folder(&request.file))),
        OnDisk::Nothing => (
            open.without(&request.file),
            Err(Refusal::NoSuchFile {
                file: request.file.clone(),
            }),
        ),
    })
}

/// The open files without `new`, a file never saved, and the event that says it is gone.
fn new_file_dropped(
    open: &OpenFiles,
    new: &OpenFile,
    request: &DiscardEditsRequest,
) -> (OpenFiles, Result<Vec<Event>, Refusal>) {
    let event = Event::FileDeleted {
        file: request.file.clone(),
        version: new.text.version(),
        author: request.author,
    };
    (open.without(&request.file), Ok(vec![event]))
}

/// The open files with `held` changed to the disk's text, and the events.
fn file_with_the_disks_text(
    workspace: &Workspace,
    open: &OpenFiles,
    held: &OpenFile,
    disk_text: &Text,
    request: &DiscardEditsRequest,
) -> (OpenFiles, Result<Vec<Event>, Refusal>) {
    if disk_text.version() == held.text.version() {
        let file = OpenFile {
            disk: LastSeen::Version(disk_text.version()),
            ..held.clone()
        };
        return (open.with(&request.file, file), Ok(Vec::new()));
    }
    let changed = file_taking_in(workspace, &request.file, held, disk_text, request.author);
    let event = changed.change.made.event(&request.file);
    (open.with(&request.file, changed.file), Ok(vec![event]))
}
