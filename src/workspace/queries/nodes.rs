//! The `nodes` query of the workspace feature: the nodes of a file, each with its id, kind, lines
//! and first line of text, narrowed by kind or by lines.

use crate::kernel::node_id::NodeId;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::file_now;

/// What the caller asks `nodes` for: the nodes of `file`, only those of `kind` when it is given,
/// and only those on `lines` (from 1, both included) when they are given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodesRequest {
    pub file: FilePath,
    pub kind: Option<String>,
    pub lines: Option<(usize, usize)>,
}

/// One node as `nodes` lists it. `now` in version A is position 106, of kind `function_item`, on
/// lines 35 to 37, with the first line `fn now(&self) -> SystemTime {`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeLine {
    /// The node's id in the file's current version.
    pub id: NodeId,
    /// Its kind, such as `function_item`. Node 0 is `file`.
    pub kind: String,
    /// Its first and last lines, counted from 1, both included.
    pub lines: (usize, usize),
    /// Its text up to the first line end.
    pub first_line: String,
}

/// The `nodes` query: the nodes of a file, in pre-order, each with its id, kind, lines and first
/// line of text, narrowed by kind or by lines.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` has 116 nodes; narrowed to the kind
/// `function_item` it has two, `at` at position 88 (lines 29 to 31) and `now` at 106 (lines 35
/// to 37). Narrowed to lines 34 to 38, it gives every node with a line in that stretch. A file
/// that is not Rust, or does not parse, has one node: the file.
///
/// A query changes nothing and never calls a command: a file that is not open is read from the
/// disk and stays closed. A path the workspace cannot read is refused (see `Refusal`).
pub fn nodes(workspace: &Workspace, request: &NodesRequest) -> Result<Vec<NodeLine>, Refusal> {
    let open = workspace.open.now()?;
    let now = file_now(workspace, &open, &request.file)?;
    Ok(node_lines(&now.file)
        .filter(|line| request.wants(line))
        .collect())
}

impl NodesRequest {
    /// Whether the line is of the kind asked for and shares a line with the lines asked for.
    fn wants(&self, line: &NodeLine) -> bool {
        let of_the_kind = self.kind.as_ref().is_none_or(|kind| *kind == line.kind);
        let on_the_lines = self
            .lines
            .is_none_or(|(from, to)| line.lines.0 <= to && from <= line.lines.1);
        of_the_kind && on_the_lines
    }
}

fn node_lines(file: &OpenFile) -> impl Iterator<Item = NodeLine> + '_ {
    let tree = &file.tree;
    (0..tree.nodes().len() as u32).map(move |position| NodeLine {
        id: tree.id(position),
        kind: tree.kind(position).to_string(),
        lines: file.lines(position),
        first_line: first_line_of(&file.node_text(position)),
    })
}

/// The node's text up to its first `\n`, without the `\r` before it in a file with `\r\n` line
/// ends.
fn first_line_of(node_text: &str) -> String {
    let first = node_text.split('\n').next().unwrap_or_default();
    first.strip_suffix('\r').unwrap_or(first).to_string()
}
