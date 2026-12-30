//! The `take_in_from_disk` command of the workspace feature: once the disk was said to have changed, looks
//! at one held file and announces what the look took in.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::hinted::Hinted;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::look_at_the_disk;

/// Whether the caller should call `take_in_from_disk` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreWaits {
    /// A file had its turn. Another may wait for its own.
    Yes,
    /// Every held file was looked at since the last hint. Nothing was looked at now.
    No,
}

/// The `take_in_from_disk` command: looks at one held file, once the disk was said to have changed, and
/// announces what the look took in. A held file is one that is open, or was until it went from the disk
/// (see `OpenFiles::held`).
///
/// A hint that the disk changed names no file, so it is followed by a round: one look at every held file,
/// in path order.
///
/// 1. Take the next file of the round. When no round is on and a hint waits, begin one first.
/// 2. Look at that file (see `look_at_the_disk`), keep what the look did to the open files, and
///    announce what it took in, if anything: the file's change, or its deletion.
///
/// One call looks at one file, so a caller calls it eleven times for a round of ten files, and the
/// announcements of each come before the next look. A hint that comes during a round waits until that one
/// has ended, and then makes one more, however many came: so every hint is followed by a look at every
/// file, and hints without pause leave no file out. The two steps are two changes of the workspace. A look
/// that panics has had its turn, and the round goes on after it.
///
/// With version A open and the disk rewritten as version D, the first call after a hint announces one
/// `FileChanged` by the disk and answers `Yes`; the second finds nothing and answers `No`. A file
/// with unsaved edits is kept as it is and announces nothing, and after our own save the look
/// finds the disk as last seen and announces nothing. A file the look refuses, such as one
/// whose bytes are no longer UTF-8, is not the command's refusal: it answers `Ok`. Such a file is closed
/// when nothing was unsaved, and one `FileUnreadable` by the disk is announced. A file found gone
/// with nothing unsaved is closed, and one `FileDeleted` by the disk is announced; under unsaved
/// edits it is kept, and nothing is announced. Once the closed file is there again, one
/// `FileChanged` by the disk leads from the text that went to the text now, with no edits when it is
/// the same. The command is refused only when the workspace is closed.
pub fn take_in_from_disk(workspace: &Workspace) -> Result<MoreWaits, Refusal> {
    match next_file_to_look_at(workspace)? {
        Some(path) => look_at(workspace, &path).map(|()| MoreWaits::Yes),
        None => Ok(MoreWaits::No),
    }
}

/// Takes the next file out of the round. `None` when the round has ended and no hint waits, or when no
/// file is held.
fn next_file_to_look_at(workspace: &Workspace) -> Result<Option<FilePath>, Refusal> {
    workspace.change(|open| {
        let (next, left) = in_a_round(workspace, open).without_the_next_to_look_at();
        if next.is_none() {
            // A round with no file held has begun and ended here: nobody comes back for it.
            workspace.disk_changes.round_has_ended();
        }
        Ok(Outcome::done(left, Vec::new(), next))
    })
}

/// The open files with the round that is on, or with a new one when none is and a hint waits. The hint is
/// taken only then: during a round it stays for the next one. Whoever comes back with no file left has looked at the last
/// one, so that is when the round before has ended.
fn in_a_round(workspace: &Workspace, open: &OpenFiles) -> OpenFiles {
    if open.is_looking() {
        return open.clone();
    }
    workspace.disk_changes.round_has_ended();
    match workspace.disk_changes.take_hint() {
        Hinted::Yes => open.with_every_file_to_look_at(),
        Hinted::No => open.clone(),
    }
}

/// Looks at the file at `path` and announces what that took in. For one that is not held any more that
/// is nothing, as a look opens no file.
fn look_at(workspace: &Workspace, path: &FilePath) -> Result<(), Refusal> {
    workspace.change(|open| {
        let looked = look_at_the_disk(workspace, open, path);
        let taken_in = looked.events_taken_in();
        Ok(Outcome::done(looked.open, taken_in, ()))
    })
}
