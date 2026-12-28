//! The `read_node` query of the workspace feature: the text of one node as it is now and its id
//! in the current version, refusing an id that cannot be followed for certain.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::node_now::NodeNow;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::file_in_nodes;

/// What the caller asks `read_node` for: the node of `file` that `node` names, as read earlier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadNodeRequest {
    pub file: FilePath,
    pub node: HeldNode,
}

/// The `read_node` query: the text of one node as it is now and its id in the current version,
/// refusing an id that cannot be followed for certain.
///
/// It follows the id as `replace_node` does, but a node that changed is not refused: its text
/// now and its new id are the answer. So `now` read at `106@5613ed51.76887934` in version A,
/// after `at` was renamed through the editor (version B), reads as position 107 of B, with the
/// same text. An id that leads to nothing or from a version not kept is refused, and so is one
/// followed through a guess, whether the node's hash changed or not: after the same rename
/// arrives from the disk (version D), the A id is refused, and the way on is to list the file's
/// nodes again (see `Refusal`).
///
/// While typed edits leave the text broken, the file is one node: any id of the file's own node reads
/// it whole, as it is now, and every other id is refused as `NotParsing`.
///
/// A query changes nothing and never calls a command: a file that is not open is read from the
/// disk and stays closed.
pub fn read_node(workspace: &Workspace, request: &ReadNodeRequest) -> Result<NodeNow, Refusal> {
    let open = workspace.open.now()?;
    let in_nodes = file_in_nodes(workspace, &open, &request.file)?;
    let position = in_nodes.followed_for_certain(&request.node, &request.file)?;
    Ok(in_nodes.file().node_now(position))
}
