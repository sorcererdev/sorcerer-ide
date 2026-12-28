//! The `file_settled` query of the workspace feature: a file as it is now with the nodes of its
//! text, or why it has none, for every command and query of the feature that names a node.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, Looked, file_now, look_at_the_disk, settled};

/// The file at `path` as it is now, with its typed edits settled, for a query that needs nodes.
///
/// It works on a copy and keeps nothing, so an id that it gives is followed later only when the same
/// text is settled: by `settle`, or by a command that names a node.
///
/// With `(` and `)` typed into version A and not settled, it is version C with 118 nodes. After `(`
/// alone it is refused as `NotParsing`.
pub(in crate::workspace) fn file_settled(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Result<SettledFile, Refusal> {
    let now = file_now(workspace, open, path)?;
    settled(workspace, path, now.file)
}

/// The same for a command that names a node: [`look_at_the_disk`], with the file settled in what it
/// found and in the open files, which the command keeps even when it then refuses. A file that had
/// nothing to settle is not opened by it.
///
/// A file that cannot be settled is refused as `NotParsing`, and stays open as it was.
///
/// This runs under the command lock, so a command calls `settle_before_the_lock` first, and a key then
/// does not wait for the parse of what was typed. It is parsed here only when keys kept coming while
/// that parsed, or when the text does not parse.
pub(in crate::workspace) fn look_and_settle(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Looked<SettledFile> {
    let Looked { now, open, closed } = look_at_the_disk(workspace, open, path);
    let now = match now {
        Ok(now) => now,
        Err(refusal) => {
            return Looked {
                now: Err(refusal),
                open,
                closed,
            };
        }
    };
    let nothing_to_settle = now.file.is_settled();
    match settled(workspace, path, now.file) {
        Ok(file) => Looked {
            open: if nothing_to_settle {
                open
            } else {
                open.with(path, file.clone())
            },
            now: Ok(FileNow {
                file,
                taken_in: now.taken_in,
                disk: now.disk,
            }),
            closed,
        },
        // A file that took in the disk's change has nothing left to settle, so no event is lost.
        Err(refusal) => Looked {
            now: Err(refusal),
            open,
            closed,
        },
    }
}
