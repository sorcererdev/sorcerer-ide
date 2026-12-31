//! The `discard_edits` command of the workspace feature: drops a file's unsaved edits and takes
//! the disk's text, or drops a file that was never saved.

use crate::kernel::text::Text;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    OnDisk, deleted_by_the_disk, file_taking_in, refuse_another_spelling, text_on_the_disk,
};

/// What the caller asks `discard_edits` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardEditsRequest {
    pub file: FilePath,
    pub author: Author,
}

/// The `discard_edits` command: the disk's text replaces the text held, as one diffed step by
/// the author or by the disk, and the file has nothing unsaved.
///
/// - A new file, made here and never saved: closed, with one `FileDeleted`. The disk is not looked
///   at, so this always works, even when another file has appeared at the path.
/// - A path that is not the file's own spelling: refused (see `refuse_another_spelling`).
/// - A file that is not open: nothing to do, no events.
/// - A file gone from the disk: closed, and refused as `NoSuchFile`. Its deletion by the disk is
///   announced, whether or not it had unsaved edits, since the file is open no longer.
/// - A disk that is not UTF-8: refused as `NotUtf8`, the file kept as it is. A folder at the path
///   is refused too, in the same way.
/// - Otherwise one `FileChanged` from the version held to the disk's, or no event when they are
///   the same text. It is by the author where the disk is as it was last seen: they take their edits
///   back. Where another program wrote the file since, it is by the disk: that text is nobody's here.
///
/// With `now` of version A commented, and the disk rewritten as version D, the file becomes D and
/// one event by the disk runs from the commented version to D. The step is a guess, so an id read before it
/// must be read again.
pub fn discard_edits(
    workspace: &Workspace,
    request: &DiscardEditsRequest,
) -> Result<Vec<Event>, Refusal> {
    let file = &request.file;
    workspace.change(|open| {
        let held = open.get(file);
        if let Some(new) = held.filter(|held| held.not_there_yet()) {
            return Ok(new_file_dropped(open, new, request));
        }
        refuse_another_spelling(workspace, file)?;
        let Some(held) = held else {
            return Ok(Outcome::told(open.clone(), Vec::new()));
        };
        let refused = |refusal| Outcome::refused(open.clone(), Vec::new(), refusal);
        Ok(match text_on_the_disk(workspace, file)? {
            OnDisk::Text(text) => file_with_the_disks_text(workspace, open, held, &text, request),
            OnDisk::NotText => refused(Refusal::NotUtf8 { file: file.clone() }),
            OnDisk::Folder => refused(Refusal::a_folder(file)),
            OnDisk::Nothing => Outcome::refused(
                open.gone(file),
                vec![deleted_by_the_disk(file, held)],
                Refusal::NoSuchFile { file: file.clone() },
            ),
        })
    })
}

/// The open files without `new`, a file never saved, and the event that says it is gone.
fn new_file_dropped(
    open: &OpenFiles,
    new: &OpenFile,
    request: &DiscardEditsRequest,
) -> Outcome<Vec<Event>> {
    let event = Event::FileDeleted {
        file: request.file.clone(),
        version: new.text().version(),
        text: new.text().clone(),
        author: request.author,
    };
    Outcome::told(open.gone(&request.file), vec![event])
}

/// The open files with `held` changed to the disk's text, and the events.
fn file_with_the_disks_text(
    workspace: &Workspace,
    open: &OpenFiles,
    held: &OpenFile,
    disk_text: &Text,
    request: &DiscardEditsRequest,
) -> Outcome<Vec<Event>> {
    let on_the_disk = LastSeen::Version(disk_text.version());
    if disk_text.version() == held.text().version() {
        let file = held.last_seen_as(on_the_disk);
        return Outcome::told(open.with(&request.file, file), Vec::new());
    }
    let author = if held.disk == on_the_disk {
        request.author
    } else {
        Author::Disk
    };
    let changed = file_taking_in(workspace, &request.file, held, disk_text, author);
    let event = changed.change.made.event(&request.file);
    Outcome::told(open.with(&request.file, changed.file), vec![event])
}
