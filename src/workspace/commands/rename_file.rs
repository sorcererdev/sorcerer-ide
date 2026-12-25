//! The `rename_file` command of the workspace feature: gives a file a new path, on the disk at
//! once, never in place of another file.

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::steps::Steps;
use crate::workspace::internals::ports::files::Renamed;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    DiskNow, FileNow, look_at_the_disk, refuse_a_file_already_there, tree_of,
};

/// What the caller asks `rename_file` to do: give `file` the path `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameFileRequest {
    pub file: FilePath,
    pub to: FilePath,
    pub author: Author,
}

/// The `rename_file` command: gives a file a new path, on the disk at once, never in place of
/// another file.
///
/// 1. Look at the file. A disk that moved under unsaved edits is refused (`ChangedOnDisk`): that
///    is for the person.
/// 2. Look at the new path. Anything there is refused, as in `create_file`: a file on the disk or
///    only open here is `AlreadyThere`. A change of case of the file's own name goes on, though a
///    disk that ignores case finds the file itself there.
/// 3. Work out the open files with the file under its new path, its unsaved edits still unsaved
///    (see `under_the_new_name`). A file that is not open is not opened, unless the new name
///    gives it other nodes: then the ids read before are refused, which only an open file can do.
/// 4. Rename the file on the disk, making the folders that are missing, unless it is not there
///    yet. The disk is touched last, so nothing can fail between the disk and the open files.
///    When the disk refuses, the file stays open as it was, under its old path.
///
/// Renaming `tests/clock.rs`, saved at version D, to `tests/fixed_clock.rs` gives one
/// `FileRenamed`. An id has no path in it, so `103@9b0ae4ec.5ba67b5e`, the second test, reads the
/// same under the new path. What the looks at the disk took in is kept even when the rename is
/// refused.
pub fn rename_file(
    workspace: &Workspace,
    request: &RenameFileRequest,
) -> Result<Vec<Event>, Refusal> {
    workspace.open.change(|open| {
        let old = look_at_the_disk(workspace, open, &request.file);
        let now = match old
            .now
            .and_then(|now| refuse_a_disk_that_moved(now, request))
        {
            Ok(now) => now,
            Err(refusal) => return Ok((old.open, Err(refusal))),
        };
        let new = look_at_the_disk(workspace, &old.open, &request.to);
        let renamed = refuse_a_path_not_free(new.now, request)
            .map(|()| open_under_the_new_path(workspace, &new.open, &now.file, request))
            .and_then(|open| rename_on_the_disk(workspace, &now.file, request).map(|()| open));
        Ok(match renamed {
            Ok(open) => (open, Ok(events(now, request))),
            Err(refusal) => (new.open, Err(refusal)),
        })
    })
}

fn refuse_a_disk_that_moved(now: FileNow, request: &RenameFileRequest) -> Result<FileNow, Refusal> {
    if now.disk != DiskNow::AsLastSeen {
        return Err(Refusal::ChangedOnDisk {
            file: request.file.clone(),
        });
    }
    Ok(now)
}

/// Goes on only when the look at the new path found no file, or found the file itself because the
/// two paths differ in the case of its name alone: `README.md` for `readme.md`, on a disk that
/// ignores case.
///
/// A folder in another case, `src/deep/a.rs` for `src/Deep/a.rs`, is refused as another spelling:
/// such a disk says the rename succeeded, and leaves the folder's name as it was.
fn refuse_a_path_not_free(
    looked: Result<FileNow, Refusal>,
    request: &RenameFileRequest,
) -> Result<(), Refusal> {
    match refuse_a_file_already_there(looked, &request.to) {
        Err(Refusal::AnotherSpelling { spelling, .. })
            if spelling == request.file && request.to.is_a_change_of_case_of(&request.file) =>
        {
            Ok(())
        }
        judged => judged,
    }
}

/// Renames the file on the disk. A file that was never saved has nothing there to rename.
fn rename_on_the_disk(
    workspace: &Workspace,
    file: &OpenFile,
    request: &RenameFileRequest,
) -> Result<(), Refusal> {
    if file.not_there_yet() {
        return Ok(());
    }
    let refused_by_the_disk = |message| Refusal::Disk {
        file: request.to.clone(),
        message,
    };
    match workspace.files.rename(&request.file, &request.to) {
        Ok(Renamed::Renamed) => Ok(()),
        Ok(Renamed::PathTaken) => Err(Refusal::AlreadyThere {
            file: request.to.clone(),
        }),
        Ok(Renamed::NotInAFolder) => Err(refused_by_the_disk(
            "part of its path is not a folder".to_string(),
        )),
        Err(message) => Err(refused_by_the_disk(message)),
    }
}

/// The open files with `file` at its new path and not at its old one. One that is not open is left
/// so when its nodes are the same under the new name.
fn open_under_the_new_path(
    workspace: &Workspace,
    open: &OpenFiles,
    file: &OpenFile,
    request: &RenameFileRequest,
) -> OpenFiles {
    let renamed = under_the_new_name(workspace, file, &request.to);
    let has_the_same_nodes = renamed.tree.nodes() == file.tree.nodes();
    if open.get(&request.file).is_none() && has_the_same_nodes {
        return open.clone();
    }
    open.without(&request.file).with(&request.to, renamed)
}

/// `file` as it is under the path `to`: the same text, last seen on the disk as before, with the
/// tree the text gives under the new name.
///
/// When that tree has the same nodes, the steps are kept, so every id read under the old name is
/// good under the new one. When it has others, as when `a.txt` becomes `a.rs`, the steps start
/// again: a position in the old tree says nothing about the new one, so an id read under the old
/// name is refused.
fn under_the_new_name(workspace: &Workspace, file: &OpenFile, to: &FilePath) -> OpenFile {
    let tree = tree_of(workspace, to, &file.text);
    // A node's hash covers its kind, so equal nodes are of the same kinds too.
    let steps = if tree.nodes() == file.tree.nodes() {
        file.steps.clone()
    } else {
        Steps::starting_again_as(&tree)
    };
    OpenFile {
        text: file.text.clone(),
        tree,
        disk: file.disk,
        steps,
    }
}

/// The disk's change the look took in, if any, then `FileRenamed`.
fn events(now: FileNow, request: &RenameFileRequest) -> Vec<Event> {
    let renamed = Event::FileRenamed {
        from: request.file.clone(),
        to: request.to.clone(),
        author: request.author,
    };
    now.taken_in.into_iter().chain([renamed]).collect()
}
