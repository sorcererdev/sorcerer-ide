//! The `save_file` command of the workspace feature: writes one file, or every file with unsaved
//! edits, to the disk.

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::ports::files::WrittenNew;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    DiskNow, FileNow, OnDisk, look_at_the_disk, refuse_another_spelling, text_on_the_disk,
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
///    one that is not open and not on the disk is refused as `NoSuchFile`. Any other with nothing unsaved
///    has nothing to save: `Ok` with no events.
/// 2. Look at the disk under each, and refuse the whole save as `ChangedOnDisk` if the disk
///    moved or the file is gone under any of them, or something is at the path of a new one, or
///    with the look's refusal, such as a file the disk now spells another way. Every file is
///    checked before any is written, so a save refused here writes nothing. As each open file on
///    the disk is its own spelling, no write lands on a file another of them holds.
/// 3. Write each file, and keep it with the version written as the version on the disk. A new
///    file is written only where nothing is, with its missing folders. If a file has appeared
///    there since the look, that file is left alone and the save is refused as `ChangedOnDisk`,
///    or as `SavedInPart` when others were written first. The same goes for `src/x/new.rs` when
///    `src/x` is a file, even one this save has just written.
///
/// With `now` of version A commented, saving that file writes its 1,072 bytes and gives
/// `FileSaved` at the commented version. Had the disk been rewritten as version D first, the save
/// is refused and the disk still holds D. What the looks learned is kept even when the save is
/// refused. The files written before a save stopped are saved, so their events are announced though
/// the reply is a refusal.
pub fn save_file(workspace: &Workspace, request: &SaveFileRequest) -> Result<Vec<Event>, Refusal> {
    workspace.change(|open| {
        refuse_a_name_not_its_own(workspace, open, request)?;
        let checked = check_every_target(workspace, open, request);
        Ok(match checked.files {
            Ok(files) => write_each(workspace, checked.open, files, request.author),
            // No events: with unsaved edits the disk's text is never taken in, nor the file closed.
            Err(refusal) => Outcome::refused(checked.open, Vec::new(), refusal),
        })
    })
}

/// Refuses a file the request names by another spelling than its own. A new file is left to the
/// look, which counts a path that has come to mean another file as changed on disk. One that is not open has to be a file
/// on the disk.
fn refuse_a_name_not_its_own(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &SaveFileRequest,
) -> Result<(), Refusal> {
    let Some(file) = &request.file else {
        return Ok(());
    };
    match open.get(file) {
        Some(held) if held.not_there_yet() => Ok(()),
        Some(_) => refuse_another_spelling(workspace, file),
        None => {
            refuse_another_spelling(workspace, file)?;
            refuse_what_is_no_file(workspace, file)
        }
    }
}

/// Refuses a path that is not open and has no file on the disk, such as `src/mian.rs` for `src/main.rs`: with nothing to
/// save there, a slip would look like a save. What the bytes of a file are does not matter here.
fn refuse_what_is_no_file(workspace: &Workspace, file: &FilePath) -> Result<(), Refusal> {
    match text_on_the_disk(workspace, file)? {
        OnDisk::Text(_) | OnDisk::NotText => Ok(()),
        OnDisk::Folder => Err(Refusal::a_folder(file)),
        OnDisk::Nothing => Err(Refusal::NoSuchFile { file: file.clone() }),
    }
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

/// Writes each file in turn. A file that cannot be written stops the save with the files written
/// so far kept as saved (see `NotWritten::refusal`).
fn write_each(
    workspace: &Workspace,
    open: OpenFiles,
    files: Vec<(FilePath, OpenFile)>,
    author: Author,
) -> Outcome<Vec<Event>> {
    let mut open = open;
    let mut events = Vec::new();
    for (path, file) in files {
        if let Err(why) = write_one(workspace, &path, &file) {
            let refusal = why.refusal(path, files_saved(&events));
            return Outcome::refused(open, events, refusal);
        }
        let version = file.text().version();
        let saved = file.last_seen_as(LastSeen::Version(version));
        open = open.with(&path, saved);
        events.push(Event::FileSaved {
            file: path,
            version,
            author,
        });
    }
    Outcome::told(open, events)
}

/// Why a file could not be written.
enum NotWritten {
    /// The file is new, and another program made one at its path since the look at the disk.
    PathTaken,
    /// The file is new, and part of its path is not a folder, such as another new file that this
    /// same save wrote.
    NotInAFolder,
    /// The disk refused, with the system's message.
    Refused(String),
}

/// Writes the whole text of `file` at `path`: over the version last seen there, or for a new
/// file only where nothing is.
fn write_one(workspace: &Workspace, path: &FilePath, file: &OpenFile) -> Result<(), NotWritten> {
    let text = file.whole_text();
    if !file.not_there_yet() {
        let written = workspace.files.write(path, text.as_bytes());
        return written.map_err(NotWritten::Refused);
    }
    match workspace.files.write_new(path, text.as_bytes()) {
        Ok(WrittenNew::Written) => Ok(()),
        Ok(WrittenNew::PathTaken) => Err(NotWritten::PathTaken),
        Ok(WrittenNew::NotInAFolder) => Err(NotWritten::NotInAFolder),
        Err(message) => Err(NotWritten::Refused(message)),
    }
}

impl NotWritten {
    /// The refusal of a save stopped at `file`, after the files in `saved` were written. With
    /// none written it says what happened to `file`, `ChangedOnDisk` or `Disk`. Otherwise it is
    /// `SavedInPart`, naming those written, so the reply never hides a file that was written.
    fn refusal(self, file: FilePath, saved: Vec<FilePath>) -> Refusal {
        if !saved.is_empty() {
            let message = self.message();
            return Refusal::SavedInPart {
                saved,
                file,
                message,
            };
        }
        match self {
            NotWritten::PathTaken | NotWritten::NotInAFolder => Refusal::ChangedOnDisk { file },
            NotWritten::Refused(message) => Refusal::Disk { file, message },
        }
    }

    /// Why the save stopped, in the words `SavedInPart` gives: "a file has appeared there".
    fn message(self) -> String {
        match self {
            NotWritten::PathTaken => "a file has appeared there".to_string(),
            NotWritten::NotInAFolder => "part of its path is not a folder".to_string(),
            NotWritten::Refused(message) => message,
        }
    }
}

/// The files the events say were saved.
fn files_saved(events: &[Event]) -> Vec<FilePath> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::FileSaved { file, .. } => Some(file.clone()),
            Event::FileChanged { .. }
            | Event::FileCreated { .. }
            | Event::FileDeleted { .. }
            | Event::FileUnreadable { .. }
            | Event::FileRenamed { .. }
            | Event::FileSettled { .. } => None,
        })
        .collect()
}
