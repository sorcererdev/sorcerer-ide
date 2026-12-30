//! The `deletion_of` query of the workspace feature: what goes with a node when it is deleted, worked out
//! and not done.

use crate::kernel::hash::Hash;
use crate::kernel::hex_start::HexStart;
use crate::workspace::internals::domain::author::Author;
use crate::workspace::internals::domain::changes::{LastChange, TimeOfTheVersion};
use crate::workspace::internals::domain::deletion::{Deletion, unit_that_goes};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::text_edit::TextEdit;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_after::{FileAfter, file_after};
use crate::workspace::queries::file_now::{DiskNow, FileNow};
use crate::workspace::queries::file_settled::file_settled;

/// The deletion of a node as a typed edit, for a caller that types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionWorkedOut {
    /// Takes out whole lines, and the blank lines that go with them. It is measured in the text as it was then.
    pub edit: TextEdit,
    /// The last change to the file that the edit was worked out after. After another one it may be wrong, though it
    /// could still land.
    pub last_change: LastChange,
    /// The first and last lines that go, counted from 1. The blank lines beside them are left out.
    pub lines: (usize, usize),
    /// The hash of the text of those lines, as `Definition` has it.
    pub lines_hash: Hash,
}

/// The `deletion_of` query: what `delete_node` would take out of `file` for `node`, worked out and not done.
///
/// For `now` of version A that is lines 35 to 37: 58 bytes, with the indent before the `fn`. It is refused where
/// `delete_node` refuses: a node that changed, one that shares its line, and a rest that would not parse.
///
/// Typed edits that wait are parsed in a copy, and so is the text without the node, with no lock held.
///
/// A query changes nothing and never calls a command.
pub fn deletion_of(
    workspace: &Workspace,
    file: &FilePath,
    node: &HeldNode,
) -> Result<DeletionWorkedOut, Refusal> {
    let open = workspace.open.now()?;
    let settled = file_settled(workspace, &open, file)?;
    let deletion = what_goes_with(workspace, file, &settled, node)?;
    let worked_out = DeletionWorkedOut {
        edit: typed(file, &settled, &deletion),
        last_change: settled.changes.last_change(),
        lines: deletion.lines,
        lines_hash: deletion.lines_hash(),
    };
    let now = FileNow {
        file: settled,
        taken_in: None,
        disk: DiskNow::AsLastSeen,
    };
    file_without(workspace, file, now, &deletion, Author::Person)?;
    Ok(worked_out)
}

/// What goes with the node that `held` names in `file`, the one at `path`, or why it cannot be deleted. The id is
/// judged before the place.
pub(in crate::workspace) fn what_goes_with(
    workspace: &Workspace,
    path: &FilePath,
    file: &SettledFile,
    held: &HeldNode,
) -> Result<Deletion, Refusal> {
    let named = file.unchanged_node(held)?;
    let facts = workspace.parser.line_facts(path);
    let unit = unit_that_goes(file, named, &facts)?;
    Ok(Deletion::of(file, &unit))
}

/// The file `now` at `path` without what `deletion` takes out, or why it must stay (see `file_after`).
pub(in crate::workspace) fn file_without(
    workspace: &Workspace,
    path: &FilePath,
    now: FileNow<SettledFile>,
    deletion: &Deletion,
    author: Author,
) -> Result<FileAfter, Refusal> {
    let facts = workspace.parser.line_facts(path);
    let edit = deletion.edit().planned_in(&now.file, &facts);
    file_after(workspace, path, now, edit, author)
}

fn typed(path: &FilePath, file: &SettledFile, deletion: &Deletion) -> TextEdit {
    let version = file.text().version().to_string();
    let edit = deletion.edit();
    TextEdit {
        file: path.clone(),
        version: HexStart::parse(&version).expect("a version is written as 32 hex digits"),
        time: TimeOfTheVersion::Latest,
        range: edit.range,
        text: edit.bytes,
    }
}
