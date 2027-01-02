//! The `open_marked` command of the workspace feature: opens a file and measures the whole lines of the node that has a mark.

use crate::workspace::commands::open_lines::{LinesOpened, opened_and_measured};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::finding::lines_most_like;
use crate::workspace::internals::domain::node_mark::NodeMark;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// What the caller asks `open_marked` for: the whole lines of the node of `file` that has the mark `mark` now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenMarkedRequest<'a> {
    pub file: &'a FilePath,
    pub mark: &'a NodeMark,
}

/// The `open_marked` command: does for a node that was marked earlier, maybe by an earlier core, what `open_lines` does for
/// one that was read. The node is found as that of a block is when a core starts: by its hash anywhere in the file, or else
/// by its first line.
///
/// `now` was marked in version A of `src/platform/adapters/fixed_clock.rs`. With two lines typed above it, it is lines 37 to
/// 39. Where the file has no node like it, it is refused as `NodeGone`, and as `NotParsing` while typed edits leave the text
/// broken.
pub fn open_marked(
    workspace: &Workspace,
    request: &OpenMarkedRequest,
) -> Result<LinesOpened, Refusal> {
    let facts = workspace.parser.line_facts(request.file);
    opened_and_measured(workspace, request.file, |in_nodes| {
        let file = in_nodes.clone().with_every_node(request.file)?;
        lines_most_like(&file, &facts, request.mark).ok_or(Refusal::NodeGone)
    })
}
