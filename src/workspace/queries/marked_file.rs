//! The `marked_file` query of the workspace feature: an open file with its nodes marked, in which the
//! nodes of blocks are then found.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::finding::MarkedFile;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `marked_file` query: the open file at `path` as it is now, with its nodes marked. Whoever has it
/// asks it where the nodes of blocks are (see [`MarkedFile::nodes_found`]).
///
/// Marking takes a few milliseconds in a file of a thousand lines, and finding takes next to none. So a
/// caller with a lock that a key waits for asks for this before it takes that lock, and finds under it.
/// While typed edits wait in the file its nodes are not known: nothing is marked, and nothing will be
/// found.
///
/// It never parses and never looks at the disk. A file that is not open is refused as `NoSuchFile`, or
/// as `NotUtf8` when its bytes stopped being text.
///
/// The open files are read once no command is running, so it is never called from inside one, which
/// would wait for itself. An event is announced a moment before the open files have what it tells of:
/// without the wait, a caller that was just told of a change could be given the text before it, and no
/// later event would send it here again.
///
/// A query changes nothing and never calls a command.
pub fn marked_file(workspace: &Workspace, path: &FilePath) -> Result<MarkedFile, Refusal> {
    let open = workspace.open.now_between_commands()?;
    let held = open_file(&open, path)?;
    if !held.is_settled() {
        return Ok(MarkedFile::with_edits_waiting());
    }
    let facts = workspace.parser.line_facts(path);
    Ok(MarkedFile::of(SettledFile::of(held.clone()), &facts))
}

/// The open file at `path`, or the refusal that a look at the disk gave when it closed the file.
pub(in crate::workspace) fn open_file<'a>(
    open: &'a OpenFiles,
    path: &FilePath,
) -> Result<&'a OpenFile, Refusal> {
    let file = || path.clone();
    match open.held(path) {
        Some(held) if !held.is_closed_to_everyone() => Ok(held),
        Some(held) if held.disk == LastSeen::NotText => Err(Refusal::NotUtf8 { file: file() }),
        _ => Err(Refusal::NoSuchFile { file: file() }),
    }
}
