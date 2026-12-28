//! The `nodes` query for a test that wants only the lines it found.

use sorcerer_ide::workspace::main::Workspace;
pub use sorcerer_ide::workspace::queries::nodes::NodesRequest;
use sorcerer_ide::workspace::{NodeLine, Refusal};

/// The lines `nodes` found, without who typed last.
pub fn nodes(workspace: &Workspace, request: &NodesRequest) -> Result<Vec<NodeLine>, Refusal> {
    sorcerer_ide::workspace::queries::nodes::nodes(workspace, request).map(|found| found.lines)
}
