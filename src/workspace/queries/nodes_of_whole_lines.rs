//! The `nodes_of_whole_lines` query of the workspace feature: the nodes of a file that fill whole
//! lines, each with those lines, as a person may add them to a document.

use crate::workspace::internals::domain::changes::LastChange;
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::node_line::NodeLine;
use crate::workspace::internals::domain::node_mark::MarkedNodes;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::whole_lines::WholeLines;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::in_nodes;
use crate::workspace::queries::file_settled::file_in_nodes;

/// The nodes of a file that fill whole lines, of one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodesOfWholeLines {
    /// The last change to the file that the nodes hold.
    pub last_change: LastChange,
    /// The file's own node, and then every other in the order of the file, each with its whole lines.
    pub nodes: Vec<(NodeLine, WholeLines)>,
}

/// The `nodes_of_whole_lines` query: the file's own node first, and then every node that fills whole
/// lines, to any depth, in the order of the file.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` gives `file` on lines 1 to 38 first. `now` is
/// among the others, on lines 35 to 37, and the `SystemTime` of line 35 is not. Of nodes that cover the
/// same bytes only the outermost is given. A file that does not parse gives its own node alone, also
/// while typed edits break it.
///
/// An open file is read as it is held, and the disk is not looked at. Any other is read from the disk,
/// and refused as `NoSuchFile` or `NotUtf8` when there is no text.
///
/// A query changes nothing and never calls a command: a file that is not open stays closed.
pub fn nodes_of_whole_lines(
    workspace: &Workspace,
    file: &FilePath,
) -> Result<NodesOfWholeLines, Refusal> {
    let in_nodes = held_or_on_the_disk(workspace, file)?;
    let file_now = in_nodes.file();
    let marked = MarkedNodes::of(file_now, &workspace.parser.line_facts(file));
    let inside = marked.iter().map(|node| {
        let line = file_now.node_line(node.unit.node);
        (line, WholeLines::of_node(file_now, node))
    });
    Ok(NodesOfWholeLines {
        last_change: file_now.changes.last_change(),
        nodes: [the_file_itself(file_now)]
            .into_iter()
            .chain(inside)
            .collect(),
    })
}

/// The file with its nodes: as held when it is open, and else from the disk.
fn held_or_on_the_disk(workspace: &Workspace, path: &FilePath) -> Result<FileInNodes, Refusal> {
    let open = workspace.open.now()?;
    match open.get(path) {
        Some(held) => Ok(in_nodes(workspace, path, OpenFile::clone(held))),
        None => file_in_nodes(workspace, &open, path),
    }
}

fn the_file_itself(file: &SettledFile) -> (NodeLine, WholeLines) {
    (file.node_line(0), WholeLines::of_the_file(file))
}
