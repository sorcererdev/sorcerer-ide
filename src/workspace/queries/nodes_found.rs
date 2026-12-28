//! The `nodes_found` query of the workspace feature: where the nodes of the blocks of one open file
//! are now.

use crate::kernel::hash::Version;
use crate::workspace::internals::domain::changes::LastChange;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::finding::{NodeFound, NodeSought, find_nodes};
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// What the caller asks `nodes_found` for: where the nodes `sought` are in `file`, in the text of
/// `version` that holds the changes up to `last_change`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodesFoundRequest {
    pub file: FilePath,
    pub version: Version,
    pub last_change: LastChange,
    pub sought: Vec<NodeSought>,
}

/// What `nodes_found` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodesFound {
    /// The text is another by now, or typed edits wait in it. A later event brings the finding.
    NotNow,
    /// For each node sought, in their order.
    Found(Vec<NodeFound>),
}

/// The `nodes_found` query: where the nodes of the blocks of one open file are now, all of them in one
/// answer (see [`find_nodes`]).
///
/// With `later` typed below `now` in version A and settled, the block of `now`, bytes 986 to 1,068 with
/// trusted edges, is `Divided` in 986 to 1,045, its own, and 1,045 to 1,068. Before `settle` the answer
/// is `NotNow`, and so it is when the text is not the one asked of, also when only its last change is
/// another.
///
/// It never parses and never looks at the disk, so a caller may ask while it holds a lock of its own. A
/// file that is not open is refused as `NoSuchFile`, or as `NotUtf8` when its bytes stopped being text.
///
/// The open files are read once no command is running, so it is never called from inside one, which
/// would wait for itself. An event is announced a moment before the open files have what it tells of:
/// without the wait, a caller that was just told of a change could be answered `NotNow` for the text
/// before it, and no later event would send it here again.
///
/// A query changes nothing and never calls a command.
pub fn nodes_found(
    workspace: &Workspace,
    request: &NodesFoundRequest,
) -> Result<NodesFound, Refusal> {
    let open = workspace.open.now_between_commands()?;
    let held = open_file(&open, &request.file)?;
    if !request.is_of_the_text_of(held) || !held.is_settled() {
        return Ok(NodesFound::NotNow);
    }
    let file = SettledFile::of(held.clone());
    let facts = workspace.parser.line_facts(&request.file);
    Ok(NodesFound::Found(find_nodes(
        &file,
        &facts,
        &request.sought,
    )))
}

impl NodesFoundRequest {
    fn is_of_the_text_of(&self, held: &OpenFile) -> bool {
        self.last_change == held.changes.last_change() && self.version == held.text().version()
    }
}

/// The open file at `path`, or the refusal that a look at the disk gave when it closed the file.
fn open_file<'a>(open: &'a OpenFiles, path: &FilePath) -> Result<&'a OpenFile, Refusal> {
    let file = || path.clone();
    match open.held(path) {
        Some(held) if !held.is_closed_to_everyone() => Ok(held),
        Some(held) if held.disk == LastSeen::NotText => Err(Refusal::NotUtf8 { file: file() }),
        _ => Err(Refusal::NoSuchFile { file: file() }),
    }
}
