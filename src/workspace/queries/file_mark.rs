//! The `file_mark` query of the workspace feature: what tells one state of a file from the next, without reading it.

use crate::workspace::internals::domain::file_mark::FileMark;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `file_mark` query: what tells one state of a file from the next, or `None` when there is no file. Whoever keeps
/// what it read of a file asks for the mark before it reads, and reads again once the mark is another.
///
/// For an open file it is the version of its text, so a key changes it and a save does not. For any other the disk is
/// asked, and no byte of the file is read. A disk that cannot say is refused as `Disk`.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn file_mark(workspace: &Workspace, file: &FilePath) -> Result<Option<FileMark>, Refusal> {
    if let Some(held) = workspace.open.now()?.get(file) {
        return Ok(Some(FileMark::Held {
            version: held.text().version(),
            length: held.text().len() as u64,
        }));
    }
    let stamp = workspace.files.stamp(file);
    let stamp = stamp.map_err(|message| Refusal::Disk {
        file: file.clone(),
        message,
    })?;
    Ok(stamp.map(FileMark::OnDisk))
}
