//! The `whole_lines` query of the workspace feature: the whole lines a node stands on, with its
//! lead and the comment after it.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::node_mark::marked_node;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::unit::is_a_root;
use crate::workspace::internals::domain::whole_lines::WholeLines;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::file_settled;

/// What the caller asks `whole_lines` for: the whole lines of the node of `file` that `node`
/// names, as read earlier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WholeLinesRequest {
    pub file: FilePath,
    pub node: HeldNode,
}

/// The `whole_lines` query: the whole lines a node stands on, with its lead and the comment after
/// it.
///
/// The node is checked as `replace_node` checks it, and its lines are found as `delete_node`
/// finds them. In version A of `src/platform/adapters/fixed_clock.rs`, `now` (node 106) gives
/// lines 35 to 37 and bytes 986 to 1,044. The third test of `tests/clock.rs` (node 188) gives
/// lines 37 to 42, its `#[test]` included. Node 0, and the grammar's root below it, give the
/// whole file: bytes 0 to 1,046 on lines 1 to 38.
///
/// An id whose node changed since is refused as `NodeChanged`, a node that shares a line with
/// other code as `SharesALine`, and a file that is not there as `NoSuchFile`. While typed edits leave
/// the text broken, every id is refused as `NotParsing`, that of the file's own node too, though `nodes`
/// gives it.
///
/// A query changes nothing and never calls a command: a file that is not open is read from the
/// disk and stays closed.
pub fn whole_lines(
    workspace: &Workspace,
    request: &WholeLinesRequest,
) -> Result<WholeLines, Refusal> {
    let open = workspace.open.now()?;
    let file = file_settled(workspace, &open, &request.file)?;
    let named = file.unchanged_node(&request.node)?;
    lines_of_the_node(workspace, &file, &request.file, named)
}

/// The whole file for a root, else the lines of the node's unit.
pub(in crate::workspace) fn lines_of_the_node(
    workspace: &Workspace,
    file: &SettledFile,
    path: &FilePath,
    named: u32,
) -> Result<WholeLines, Refusal> {
    if is_a_root(file, named) {
        return Ok(WholeLines::of_the_file(file));
    }
    let facts = workspace.parser.line_facts(path);
    let node = marked_node(file, named, &facts)?;
    Ok(WholeLines::of_node(file, &node))
}
