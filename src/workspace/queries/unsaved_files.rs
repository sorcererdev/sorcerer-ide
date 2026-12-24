//! The `unsaved_files` query of the workspace feature: each open file with unsaved edits, and
//! whether its disk copy has moved.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{DiskNow, file_now};

/// One open file with unsaved edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedFile {
    pub file: FilePath,
    /// Whether the disk now holds something other than what the workspace last saw there, or the
    /// file is gone, or the path of a new file is taken: a save would be refused. It is false for
    /// a new file whose path is a link that leads nowhere, or lies beneath one, though that save
    /// is refused too: a look finds nothing there, and only the write finds the link.
    pub disk_moved: bool,
}

/// The `unsaved_files` query: each open file with unsaved edits, in path order, and whether its
/// disk copy has moved. The disk is read through the files port each time and nothing is stored.
///
/// With `now` of version A commented and not saved, the answer is that file with `disk_moved`
/// false. If the disk is then rewritten as version D it is true; if the disk is rewritten with
/// exactly the text held, the file is no longer unsaved and is not listed.
pub fn unsaved_files(workspace: &Workspace) -> Result<Vec<UnsavedFile>, Refusal> {
    let open = workspace.open.now()?;
    unsaved_in(workspace, &open)
}

/// The files of `open` with unsaved edits, as `unsaved_files` gives them: for a command, which
/// holds the open files under the command lock.
pub(in crate::workspace) fn unsaved_in(
    workspace: &Workspace,
    open: &OpenFiles,
) -> Result<Vec<UnsavedFile>, Refusal> {
    let mut unsaved = Vec::new();
    for (path, _) in open.iter().filter(|(_, held)| held.unsaved()) {
        let now = file_now(workspace, open, path)?;
        if now.file.unsaved() {
            unsaved.push(UnsavedFile {
                file: path.clone(),
                disk_moved: now.disk != DiskNow::AsLastSeen,
            });
        }
    }
    Ok(unsaved)
}
