//! The `nodes` query of the workspace feature: the nodes of a file, each with its id, kind, lines
//! and first line of text, narrowed by kind or by lines.

use crate::workspace::internals::domain::author::Author;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::node_line::NodeLine;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::file_in_nodes;

/// What the caller asks `nodes` for: the nodes of `file`, only those of `kind` when it is given,
/// and only those on `lines` (from 1, both included) when they are given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodesRequest {
    pub file: FilePath,
    pub kind: Option<String>,
    pub lines: Option<(usize, usize)>,
}

/// What `nodes` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodesFound {
    /// The nodes asked for, in pre-order.
    pub lines: Vec<NodeLine>,
    /// Who typed last, when typed edits broke the file and it is one node until it parses. A file
    /// opened broken, or replaced by text that is still broken, has nobody here, even when a person
    /// then types on in it: it was broken before they typed.
    pub typed_broken_by: Option<Author>,
}

/// The `nodes` query: the nodes of a file, in pre-order, each with its id, kind, lines and first
/// line of text, narrowed by kind or by lines.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` has 116 nodes; narrowed to the kind
/// `function_item` it has two, `at` at position 88 (lines 29 to 31) and `now` at 106 (lines 35
/// to 37). Narrowed to lines 34 to 38, it gives every node with a line in that stretch. A file
/// of a language with no grammar, such as `LICENSE`, or that does not parse, has one node: the file.
/// With `(` typed into version A that is all there is, on lines 1 to 38, until `)` is typed too,
/// and `typed_broken_by` says who typed the `(`.
///
/// A query changes nothing and never calls a command: a file that is not open is read from the
/// disk and stays closed. A path the workspace cannot read is refused (see `Refusal`).
pub fn nodes(workspace: &Workspace, request: &NodesRequest) -> Result<NodesFound, Refusal> {
    let open = workspace.open.now()?;
    let in_nodes = file_in_nodes(workspace, &open, &request.file)?;
    let lines = node_lines(in_nodes.file())
        .filter(|line| request.wants(line))
        .collect();
    Ok(NodesFound {
        lines,
        typed_broken_by: in_nodes.typed_broken_by(),
    })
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

fn node_lines(file: &SettledFile) -> impl Iterator<Item = NodeLine> + '_ {
    (0..file.tree().nodes().len() as u32).map(|position| file.node_line(position))
}
