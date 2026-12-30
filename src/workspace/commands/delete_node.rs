//! The `delete_node` command of the workspace feature: removes a node, with its lead and the
//! lines they stand on.

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::deletion_of::{file_without, what_goes_with};
use crate::workspace::queries::file_now::FileNow;
use crate::workspace::queries::file_settled::look_and_settle;

/// What the caller asks `delete_node` to do: remove the node of `file` that `node` names, as
/// `author` read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteNodeRequest {
    pub file: FilePath,
    pub node: HeldNode,
    pub author: Author,
}

/// What a delete did: everything that was removed, and the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleted {
    /// The first and last lines removed, counted from 1 in the version before, both included.
    /// The blank lines that went with them are left out.
    pub lines: (usize, usize),
    /// Those lines as they stood, the indent of the first included, with no final line end. Only
    /// the node was read by its author, so the attributes and comments that went with it are
    /// seen here.
    pub text: String,
    /// One `FileChanged`, from the old version to the new, after the change taken in from the
    /// disk first, if the disk had moved under a file with nothing unsaved.
    pub events: Vec<Event>,
}

/// The `delete_node` command: removes a node, with its lead and the lines they stand on.
///
/// 1. Take the file as it is now, after a look at the disk. What the look took in is kept even
///    when the delete is then refused. So are the nodes of the text as typed (see
///    `look_and_settle`): in a text that typed edits broke every id is refused as `NotParsing`, the
///    file's own too.
/// 2. Follow the held id to the node it names now (see `SettledFile::unchanged_node`), refusing it
///    when the node is gone, changed or followed by a guess.
/// 3. Find the lines the node stands on with its attributes and comments (see `unit_of`),
///    refusing the file's root and a node that shares a line. A node that is all of its parent
///    stands for it (see `node_stood_for`).
/// 4. Remove those lines and the blank lines they would leave doubled or stranded (see
///    `Deletion`), and parse, refusing a delete that breaks a clean parse or that would change a
///    value beside it (see `file_after`).
/// 5. Keep the new file with one more step, and give back what was removed.
///
/// In step 3 of §2, the third test of `tests/clock.rs` was read as `188@f5742195.88cb94e6`, before
/// another test was put in above it. It is now node 234, unchanged, so lines 45 to 50 go: its
/// `#[test]` and its function. Blank line 44 goes too, as nothing is left below it.
///
/// In `#[cfg(x)]` above `if a { … }`, the `if_expression` is all of its `expression_statement`,
/// so either id deletes both lines. Were the attribute left, it would apply to the next statement.
///
/// An attribute or comment named by its own id goes alone: deleting node 185 of version A, the
/// `#[test]` on line 37, leaves the function below it. An insert takes that id for the whole test
/// (see `insert_node`), a delete does not.
pub fn delete_node(workspace: &Workspace, request: &DeleteNodeRequest) -> Result<Deleted, Refusal> {
    workspace.change_worked_out_ahead(&request.file, |open| {
        let looked = look_and_settle(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let deleted = looked
            .now
            .and_then(|now| file_with_the_node_deleted(workspace, now, request));
        Ok(match deleted {
            Ok((file, deleted)) => {
                let open = looked.open.with(&request.file, file);
                Outcome::done(open, deleted.events.clone(), deleted)
            }
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// The file now without the lines of the node the request names, and the reply.
fn file_with_the_node_deleted(
    workspace: &Workspace,
    now: FileNow<SettledFile>,
    request: &DeleteNodeRequest,
) -> Result<(SettledFile, Deleted), Refusal> {
    let deletion = what_goes_with(workspace, &request.file, &now.file, &request.node)?;
    let after = file_without(workspace, &request.file, now, &deletion, request.author)?;
    let deleted = Deleted {
        lines: deletion.lines,
        text: deletion.text,
        events: after.events,
    };
    Ok((after.file, deleted))
}
