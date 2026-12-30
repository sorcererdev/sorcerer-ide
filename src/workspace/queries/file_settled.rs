//! The `file_settled` query of the workspace feature: a file as it is now with the nodes of its
//! text, for every command and query of the feature that names a node.
//!
//! A file that typed edits broke has one node, its own. Whoever can do with that one, to read, replace
//! or delete the file whole, asks for the [`FileInNodes`] (`file_in_nodes`, `look_in_nodes`). Whoever
//! works inside a file asks for the [`SettledFile`] (`file_settled`, `look_and_settle`), and is refused.

use crate::workspace::internals::domain::author::Event;
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, Looked, file_now, in_nodes, look_at_the_disk};

/// The file at `path` as it is now, with the nodes that can be named in it, for a query that can do with
/// the file as one node.
///
/// It works on a copy and keeps nothing, so an id that it gives is followed later only when the same
/// text is settled: by `settle`, or by a command that names a node.
///
/// With `(` and `)` typed into version A and not settled, it is version C with 118 nodes. After `(`
/// alone it is version B with one.
pub(in crate::workspace) fn file_in_nodes(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Result<FileInNodes, Refusal> {
    let now = file_now(workspace, open, path)?;
    Ok(in_nodes(workspace, path, now.file))
}

/// The same with no look at the disk for an open file: that one is given as it is held.
pub(in crate::workspace) fn held_or_on_the_disk(
    workspace: &Workspace,
    path: &FilePath,
) -> Result<FileInNodes, Refusal> {
    let open = workspace.open.now()?;
    match open.get(path) {
        Some(held) => Ok(in_nodes(workspace, path, OpenFile::clone(held))),
        None => file_in_nodes(workspace, &open, path),
    }
}

/// The same for a query that works inside a file: one that typed edits broke is refused as
/// `NotParsing`.
pub(in crate::workspace) fn file_settled(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Result<SettledFile, Refusal> {
    file_in_nodes(workspace, open, path)?.with_every_node(path)
}

/// The same as [`file_in_nodes`] for a command: [`look_at_the_disk`], with the file settled in what it
/// found and in the open files, which the command keeps even when it then refuses. A file that had
/// nothing to settle is not opened by it.
///
/// A file that typed edits broke is one node in `now`, and in `open` as it was, edits waiting: so a
/// command that is then refused does not end the steps that an older id is followed through.
///
/// It may parse, so a command does not begin with it under the command lock, where a key would wait: it
/// runs in `Workspace::change_worked_out_ahead`, or, as `delete_file` does, calls
/// `settle_before_the_lock` first.
pub(in crate::workspace) fn look_in_nodes(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Looked<FileInNodes> {
    let Looked {
        now, open, closed, ..
    } = look_at_the_disk(workspace, open, path);
    let now = match now {
        Ok(now) => now,
        Err(refusal) => {
            return Looked {
                now: Err(refusal),
                open,
                closed,
                settled: None,
            };
        }
    };
    let nothing_to_settle = now.file.is_settled();
    let file = in_nodes(workspace, path, now.file);
    let (open, settled) = match &file {
        FileInNodes::Settled(file) if !nothing_to_settle => {
            let recorded = Event::FileSettled {
                file: path.clone(),
                version: file.text().version(),
            };
            (open.with(path, file.clone()), Some(recorded))
        }
        FileInNodes::Settled(_) | FileInNodes::TypedBroken { .. } => (open, None),
    };
    Looked {
        now: Ok(FileNow {
            file,
            taken_in: now.taken_in,
            disk: now.disk,
        }),
        open,
        closed,
        settled,
    }
}

/// The same for a command that works inside a file: one that typed edits broke is refused as
/// `NotParsing`, and stays open as it was.
pub(in crate::workspace) fn look_and_settle(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Looked<SettledFile> {
    let Looked {
        now,
        open,
        closed,
        settled,
    } = look_in_nodes(workspace, open, path);
    // A file that took in the disk's change has no typed edits left, so no event is lost when it is
    // refused.
    let now = now.and_then(|now| {
        Ok(FileNow {
            file: now.file.with_every_node(path)?,
            taken_in: now.taken_in,
            disk: now.disk,
        })
    });
    Looked {
        now,
        open,
        closed,
        settled,
    }
}
