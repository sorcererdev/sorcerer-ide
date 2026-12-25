//! The `file_after` query of the workspace feature: a file as an edit would leave it, and the
//! events of that edit, for the commands that change the inside of a file. It keeps nothing: the
//! command does.

use std::sync::Arc;

use crate::kernel::carry::Map;
use crate::kernel::kept::Applied;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_edit::LineEdit;
use crate::workspace::internals::domain::open_file::{ChangedFile, OpenFile};
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::value_beside::refuse_a_changed_value;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, tree_of};

/// A file as an edit would leave it.
pub(in crate::workspace) struct FileAfter {
    /// The file the edit was made in.
    pub before: OpenFile,
    /// The file with the edit's text, its tree, and one step more.
    pub file: OpenFile,
    /// Where each node of the file before went, or `None` when either parse is broken.
    pub map: Option<Arc<Map>>,
    /// One `FileChanged`, from the old version to the new, after the change the look took in from
    /// the disk, if there was one.
    pub events: Vec<Event>,
}

/// The `file_after` query: the file `now` at `path` as the edit that gave `applied` would leave
/// it, by `author`.
///
/// 1. Parse the new text, refusing it as `BreaksTheParse` when the file parsed cleanly before
///    and would not after. A file that was broken already may stay broken.
/// 2. Carry the file's nodes across the edit, as one more step.
/// 3. Tell what happened: the disk's change first, if the look took one in, then this edit.
///
/// In step 1 of §2, 276 bytes go in at byte 1,266 of version A of `tests/clock.rs`. The file
/// after is version B, with 258 nodes where A had 212; the map takes node 188 to node 234; and
/// the one event is the change from `f5742195` to `6710f452`.
pub(in crate::workspace) fn file_after(
    workspace: &Workspace,
    path: &FilePath,
    now: FileNow,
    applied: Applied,
    author: Author,
) -> Result<FileAfter, Refusal> {
    let before = now.file;
    let tree = tree_of(workspace, path, &applied.text);
    if before.tree.parse() == Parse::Clean && tree.parse() == Parse::Broken {
        return Err(Refusal::BreaksTheParse);
    }
    let ChangedFile { file, map } = before.changed(applied, tree, author);
    let edited = Event::FileChanged {
        file: path.clone(),
        old: before.text.version(),
        new: file.text.version(),
        author,
    };
    Ok(FileAfter {
        before,
        file,
        map,
        events: now.taken_in.into_iter().chain([edited]).collect(),
    })
}

/// The file `now` as an edit of whole lines would leave it: [`file_after`], for the commands that
/// put lines in or take them out. An edit that would change a value beside it is refused as
/// `ChangesANodeBeside` (see `refuse_a_changed_value`).
pub(in crate::workspace) fn file_after_lines(
    workspace: &Workspace,
    path: &FilePath,
    now: FileNow,
    edit: &LineEdit,
    author: Author,
) -> Result<FileAfter, Refusal> {
    let facts = workspace.parser.line_facts(path);
    let applied = edit.applied_to(&now.file, &facts);
    let after = file_after(workspace, path, now, applied, author)?;
    if let Some(map) = &after.map {
        refuse_a_changed_value(&after.before, &after.file, map, &edit.range, &facts)?;
    }
    Ok(after)
}
