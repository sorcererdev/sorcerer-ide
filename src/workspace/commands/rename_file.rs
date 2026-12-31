//! The `rename_file` command of the workspace feature: gives a file a new path, on the disk at
//! once, never in place of another file.

use crate::kernel::text::Text;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::Changes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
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
///    disk that ignores case finds the file itself there. A file open at the new path that is gone
///    from the disk, with nothing unsaved, is closed by the look, and its deletion is told of first.
/// 3. Work out the open files with the file under its new path, its unsaved edits still unsaved
///    (see `under_the_new_name`). A file that is not open is opened only where a file had gone from the
///    new path.
/// 4. Rename the file on the disk, making the folders that are missing, unless it is not there
///    yet. The disk is touched last, so nothing can fail between the disk and the open files.
///    When the disk refuses, the file stays open as it was, under its old path.
///
/// Renaming `tests/clock.rs`, saved at version D, to `tests/fixed_clock.rs` gives one
/// `FileRenamed`. An id has no path in it, so `103@9b0ae4ec.5ba67b5e`, the second test, reads the
/// same under the new path. After a rename to a name of another language the nodes must be listed
/// again. What the looks at the disk took in is kept even when the rename is refused.
pub fn rename_file(
    workspace: &Workspace,
    request: &RenameFileRequest,
) -> Result<Vec<Event>, Refusal> {
    workspace.change(|open| {
        let old = look_at_the_disk(workspace, open, &request.file);
        let old_taken_in = old.events_taken_in();
        let now = match old
            .now
            .and_then(|now| refuse_a_disk_that_moved(now, request))
        {
            Ok(now) => now,
            Err(refusal) => return Ok(Outcome::refused(old.open, old_taken_in, refusal)),
        };
        let new = look_at_the_disk(workspace, &old.open, &request.to);
        let both_taken_in = [old_taken_in, new.events_taken_in()].concat();
        let renamed = refuse_a_path_not_free(new.now, request)
            .map(|()| open_under_the_new_path(workspace, &new.open, &now.file, request))
            .and_then(|open| rename_on_the_disk(workspace, &now.file, request).map(|()| open));
        Ok(match renamed {
            Ok(open) => Outcome::told(open, events(both_taken_in, now.file.text(), request)),
            Err(refusal) => Outcome::refused(new.open, both_taken_in, refusal),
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

/// The open files with `file` at its new path and not at its old one. A file that is not open is
/// left so, but for the case below. Either way the next change at the new path has the number after the
/// higher of the two paths' last ones, so no number names two changes there.
///
/// Where a file had gone from the new path, its text is dropped, and the renamed file is open there even
/// when nobody had it open: a block that was of that path can then be found in its text.
fn open_under_the_new_path(
    workspace: &Workspace,
    open: &OpenFiles,
    file: &OpenFile,
    request: &RenameFileRequest,
) -> OpenFiles {
    let changes = file
        .changes
        .under_a_path_that_had(open.last_change(&request.to));
    if open.get(&request.file).is_none() && open.held(&request.to).is_none() {
        return open.with_a_closed_file_at(&request.to, changes.last_change());
    }
    let renamed = under_the_new_name(workspace, file, changes, request);
    open.gone(&request.file).with(&request.to, renamed)
}

/// `file` as it is under its new path: the same text, last seen on the disk as before.
///
/// Under a name of the same language, as when `a.yml` becomes `a.yaml`, its nodes and steps are
/// kept, so every id read under the old name is good under the new one. Under a name of another
/// language, as when `a.md` becomes `a.yaml`, they are worked out again from the text, as if the
/// file had just been opened: an id read under the old name is good only when the new tree gives
/// that very id too (see `Steps`). The changes are of the text and not of its nodes, so
/// `changes` are given to it whichever the name.
fn under_the_new_name(
    workspace: &Workspace,
    file: &OpenFile,
    changes: Changes,
    request: &RenameFileRequest,
) -> OpenFile {
    if workspace.parser.same_language(&request.file, &request.to) {
        return file.with_changes(changes);
    }
    let tree = tree_of(workspace, &request.to, file.text());
    SettledFile::starting_with(file.text().clone(), tree, file.disk, changes).into()
}

/// What the looks at the two paths took in, if anything, then `FileRenamed`.
fn events(taken_in: Vec<Event>, text: &Text, request: &RenameFileRequest) -> Vec<Event> {
    let renamed = Event::FileRenamed {
        from: request.file.clone(),
        to: request.to.clone(),
        text: text.clone(),
        author: request.author,
    };
    taken_in.into_iter().chain([renamed]).collect()
}
