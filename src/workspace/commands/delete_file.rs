//! The `delete_file` command of the workspace feature: takes a file away, from the disk and from
//! the open files.

use crate::workspace::commands::settle::settle_before_the_lock;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{DiskNow, FileNow};
use crate::workspace::queries::file_settled::look_in_nodes;

/// What the caller asks `delete_file` to do: take `file` away, with `node`, the id of the file's
/// own node (position 0), as `author` read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteFileRequest {
    pub file: FilePath,
    pub node: HeldNode,
    pub author: Author,
}

/// The `delete_file` command: takes a file away, from the disk and from the open files.
///
/// 1. Take the file as it is now, after a look at the disk. What the look took in is kept even
///    when the delete is then refused. So are the nodes of the text as typed (see
///    `look_in_nodes`). A file that typed edits broke has its own node, the only one a delete needs.
/// 2. Refuse a disk that moved under unsaved edits (`ChangedOnDisk`): that is for the person.
/// 3. Refuse a node other than the file's own (`NodeInsideTheFile`) before the id is judged, so
///    an agent that mixes up `delete_node` and `delete_file` never loses the file.
/// 4. Refuse an id from before the latest change (see `FileInNodes::unchanged_node`). Unsaved edits
///    do not stop the delete: whoever deletes has read the text as it is now.
/// 5. Remove the file from the disk, unless it is not there yet, and close it. The disk is not
///    touched before every refusal above is ruled out. A disk that refuses is `Disk`, and the
///    file stays open as it was.
///
/// The look at the disk and the removal are two steps, so another program that rewrites the file
/// between them loses its new text with the file: the same gap `mv` and `rm` have. It is named in
/// the `Files` port's `remove`, and the core cannot close it.
///
/// Deleting `tests/clock.rs` with `0@f5742195.…` of its text as it is now removes it from the
/// disk and gives one `FileDeleted` with that version. With `113@…`, the second test, nothing is
/// touched and the answer is `NodeInsideTheFile`. A file made with `create_file` and never saved
/// is only closed.
pub fn delete_file(
    workspace: &Workspace,
    request: &DeleteFileRequest,
) -> Result<Vec<Event>, Refusal> {
    settle_before_the_lock(workspace, &request.file)?;
    workspace.change(|open| {
        let looked = look_in_nodes(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let deleted = looked
            .now
            .and_then(|now| take_away(workspace, now, request));
        Ok(match deleted {
            Ok(events) => Outcome::told(looked.open.gone(&request.file), events),
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// Removes the file `now` from the disk, once the request is ruled free of every refusal, and
/// gives the events: the disk's change the look took in, if any, then `FileDeleted`.
fn take_away(
    workspace: &Workspace,
    now: FileNow<FileInNodes>,
    request: &DeleteFileRequest,
) -> Result<Vec<Event>, Refusal> {
    refuse_a_request_that_is_not_for_this_file(&now, request)?;
    let file = now.file.file();
    if !file.not_there_yet() {
        workspace
            .files
            .remove(&request.file)
            .map_err(|message| Refusal::Disk {
                file: request.file.clone(),
                message,
            })?;
    }
    let deleted = Event::FileDeleted {
        file: request.file.clone(),
        version: file.text().version(),
        text: file.text().clone(),
        author: request.author,
    };
    Ok(now.taken_in.into_iter().chain([deleted]).collect())
}

/// Goes on only when the disk is as last seen, the node is the file's own, and its id is of the
/// text now, judged in that order.
fn refuse_a_request_that_is_not_for_this_file(
    now: &FileNow<FileInNodes>,
    request: &DeleteFileRequest,
) -> Result<(), Refusal> {
    if now.disk != DiskNow::AsLastSeen {
        return Err(Refusal::ChangedOnDisk {
            file: request.file.clone(),
        });
    }
    if request.node.position != 0 {
        return Err(Refusal::NodeInsideTheFile {
            file: request.file.clone(),
        });
    }
    now.file
        .unchanged_node(&request.node, &request.file)
        .map(|_| ())
}
