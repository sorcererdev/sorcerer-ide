//! The `save_file` command of the workspace feature: writes one file, or every file with unsaved
//! edits, to the disk.

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    DiskNow, FileNow, look_at_the_disk, refuse_another_spelling,
};

/// What the caller asks `save_file` to do: write `file`, or every file with unsaved edits when
/// it is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFileRequest {
    pub file: Option<FilePath>,
    pub author: Author,
}

/// The `save_file` command: writes the text held of each file to be saved, whole, and says so
/// with one `FileSaved` each.
///
/// 1. Find the files to save: the one named, or every file with unsaved edits, in path order. A
///    named file that is not the file's own spelling is refused (see `refuse_another_spelling`);
///    one that is not open, or has nothing unsaved, has nothing to save: `Ok` with no events.
/// 2. Look at the disk under each, and refuse the whole save as `ChangedOnDisk` if the disk
///    moved or the file is gone under any of them, or with the look's refusal, such as a file
///    the disk now spells another way. Every file is checked before any is written, so a refused
///    save writes nothing. As each open file is its own spelling, no two are one file on the disk,
///    and no write lands on a file another of them holds.
/// 3. Write each file, and keep it with the version written as the version on the disk.
///
/// With `now` of version A commented, saving that file writes its 1,072 bytes and gives
/// `FileSaved` at the commented version. Had the disk been rewritten as version D first, the save
/// is refused and the disk still holds D. What the looks learnt is kept even when the save is
/// refused.
pub fn save_file(workspace: &Workspace, request: &SaveFileRequest) -> Result<Vec<Event>, Refusal> {
    workspace.open.change(|open| {
        if let Some(file) = &request.file {
            refuse_another_spelling(workspace, file)?;
        }
        let checked = check_every_target(workspace, open, request);
        Ok(match checked.files {
            Ok(files) => write_each(workspace, checked.open, files, request.author),
            Err(refusal) => (checked.open, Err(refusal)),
        })
    })
}

/// The files ready to write, or why the save is refused, and the open files with what the looks
/// at the disk took in.
struct Checked {
    files: Result<Vec<(FilePath, OpenFile)>, Refusal>,
    open: OpenFiles,
}

fn check_every_target(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &SaveFileRequest,
) -> Checked {
    let mut open = open.clone();
    let mut files = Vec::new();
    for path in targets(&open, request) {
        let looked = look_at_the_disk(workspace, &open, &path);
        open = looked.open;
        match looked.now.and_then(|now| ready_to_write(now, &path)) {
            Ok(Some(file)) => files.push((path, file)),
            Ok(None) => {}
            Err(refusal) => {
                return Checked {
                    files: Err(refusal),
                    open,
                };
            }
        }
    }
    Checked {
        files: Ok(files),
        open,
    }
}

/// The paths with unsaved edits that the request names, or all of them, in path order.
fn targets(open: &OpenFiles, request: &SaveFileRequest) -> Vec<FilePath> {
    open.iter()
        .filter(|(path, held)| {
            held.unsaved() && request.file.as_ref().is_none_or(|file| file == *path)
        })
        .map(|(path, _)| path.clone())
        .collect()
}

/// The file as it should be written, `None` when the look found nothing to write after all (the
/// disk holds the text held already), or `ChangedOnDisk` when the disk moved or the file is gone.
fn ready_to_write(now: FileNow, path: &FilePath) -> Result<Option<OpenFile>, Refusal> {
    if now.disk != DiskNow::AsLastSeen {
        return Err(Refusal::ChangedOnDisk { file: path.clone() });
    }
    Ok(now.file.unsaved().then_some(now.file))
}

/// Writes each file in turn. A write the disk refuses stops the save with the files written so
/// far kept as saved: refused as `Disk` when it was the first, and as `SavedInPart`, naming those
/// written, when it was not, so the reply never hides a file that was written.
fn write_each(
    workspace: &Workspace,
    open: OpenFiles,
    files: Vec<(FilePath, OpenFile)>,
    author: Author,
) -> (OpenFiles, Result<Vec<Event>, Refusal>) {
    let mut open = open;
    let mut events = Vec::new();
    for (path, file) in files {
        let written = workspace.files.write(&path, file.whole_text().as_bytes());
        if let Err(message) = written {
            return (open, Err(stopped_at(path, message, &events)));
        }
        let version = file.text.version();
        let saved = OpenFile {
            disk: Some(version),
            ..file
        };
        open = open.with(&path, saved);
        events.push(Event::FileSaved {
            file: path,
            version,
            author,
        });
    }
    (open, Ok(events))
}

/// The refusal of a save the disk stopped at `file`, after the saves of `events`.
fn stopped_at(file: FilePath, message: String, events: &[Event]) -> Refusal {
    let saved: Vec<FilePath> = events
        .iter()
        .filter_map(|event| match event {
            Event::FileSaved { file, .. } => Some(file.clone()),
            Event::FileChanged { .. } => None,
        })
        .collect();
    if saved.is_empty() {
        Refusal::Disk { file, message }
    } else {
        Refusal::SavedInPart {
            saved,
            file,
            message,
        }
    }
}
