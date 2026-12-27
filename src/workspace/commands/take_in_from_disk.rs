//! The `take_in_from_disk` command of the workspace feature: looks at one held file that changed on
//! disk and announces what the look took in.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::look_at_the_disk;

/// Whether the caller should call `take_in_from_disk` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreWaits {
    /// A file was looked at. Another path may wait in the port.
    Yes,
    /// The port had no path of a held file left. Nothing was looked at.
    No,
}

/// The `take_in_from_disk` command: looks at one held file that changed on disk and announces what
/// the look took in. A held file is one that is open, or was until it went from the disk (see
/// `OpenFiles::holds`).
///
/// 1. Take paths from the port until one is of a held file, or none is left. Any other path is
///    dropped: with nothing held, there is no change to take in.
/// 2. Look at that file (see `look_at_the_disk`), keep what the look did to the open files, and
///    announce what it took in, if anything: the file's change, or its deletion.
///
/// All of it runs in one `Workspace::change`, so the path is taken while the command lock is held.
/// One call looks at one file, so a caller that is told of ten files calls it ten times and the
/// announcements of each come before the next look.
///
/// With version A open and the disk rewritten as version D, the first call announces one
/// `FileChanged` by the disk and answers `Yes`; the second finds nothing and answers `No`. A file
/// with unsaved edits is kept as it is and announces nothing, and our own save, told as a change on
/// disk, finds the disk as last seen and announces nothing. A file the look refuses, such as one
/// whose bytes are no longer UTF-8, is not the command's refusal: it answers `Ok`. A file found gone
/// with nothing unsaved is closed, and one `FileDeleted` by the disk is announced; under unsaved
/// edits it is kept, and nothing is announced. Once the closed file is there again, one
/// `FileChanged` by the disk leads from the text that went to the text now, with no edits when it is
/// the same. The command is refused only when the workspace is closed.
pub fn take_in_from_disk(workspace: &Workspace) -> Result<MoreWaits, Refusal> {
    workspace.change(|open| {
        let Some(path) = next_path_held(workspace, open) else {
            return Ok(Outcome::done(open.clone(), Vec::new(), MoreWaits::No));
        };
        let looked = look_at_the_disk(workspace, open, &path);
        let taken_in = looked.events_taken_in();
        Ok(Outcome::done(looked.open, taken_in, MoreWaits::Yes))
    })
}

/// The first path the port gives that is of a held file, or `None` when the port runs dry.
fn next_path_held(workspace: &Workspace, open: &OpenFiles) -> Option<FilePath> {
    std::iter::from_fn(|| workspace.disk_changes.next_changed()).find(|path| open.holds(path))
}
