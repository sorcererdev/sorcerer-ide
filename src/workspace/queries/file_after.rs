//! The `file_after` query of the workspace feature: a file as an edit would leave it, and the
//! events of that edit, for the commands that change the inside of a file. It keeps nothing: the
//! command does.

use std::sync::Arc;

use crate::kernel::carry::Map;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::edited_place::{EditMade, EditedPlace, PlannedEdit};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::landing::refuse_text_that_lands_elsewhere;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::domain::open_file::{ChangedFile, OpenFile};
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::value_beside::refuse_a_changed_value;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, tree_of};

/// A file as an edit would leave it.
pub(in crate::workspace) struct FileAfter {
    /// The file with the edit's text, its tree, and one step more.
    pub file: OpenFile,
    /// Where each node of the file before went, or `None` when either parse is broken.
    pub map: Option<Arc<Map>>,
    /// One `FileChanged`, from the old version to the new, after the change the look took in from
    /// the disk, if there was one.
    pub events: Vec<Event>,
}

/// The `file_after` query: the file `now` at `path` as `edit` would leave it, by `author`.
///
/// 1. Parse the new text, refusing it as `BreaksTheParse` when the file parsed cleanly before
///    and would not after. A file that was broken already may stay broken.
/// 2. Carry the file's nodes across the edit, as one more step.
/// 3. Refuse an edit that does more than was asked (see `refuse_more_than_was_asked`).
/// 4. Tell what happened: the disk's change first, if the look took one in, then this edit.
///
/// In step 1 of §2, 276 bytes go in at byte 1,266 of version A of `tests/clock.rs`. The file
/// after is version B, with 258 nodes where A had 212; the map takes node 188 to node 234; and
/// the one event is the change from `f5742195` to `6710f452`.
pub(in crate::workspace) fn file_after(
    workspace: &Workspace,
    path: &FilePath,
    now: FileNow,
    edit: PlannedEdit,
    author: Author,
) -> Result<FileAfter, Refusal> {
    let before = now.file;
    let tree = tree_of(workspace, path, &edit.applied.text);
    if before.tree.parse() == Parse::Clean && tree.parse() == Parse::Broken {
        return Err(Refusal::BreaksTheParse);
    }
    let changed = before.changed(edit.applied, tree, author);
    let facts = workspace.parser.line_facts(path);
    refuse_more_than_was_asked(&before, &changed, &edit.place, &facts)?;
    let ChangedFile { file, map } = changed;
    let edited = Event::FileChanged {
        file: path.clone(),
        old: before.text.version(),
        new: file.text.version(),
        author,
    };
    Ok(FileAfter {
        file,
        map,
        events: now.taken_in.into_iter().chain([edited]).collect(),
    })
}

/// Refuses an edit that does more than was asked, in a language where the indent of a line says what
/// it is part of: `ChangesANodeBeside` when a value beside it has another text, and else
/// `LandsElsewhere` when part of the text is not in its place. A file that is, or was, one node for a
/// broken parse has no map, and is not checked.
fn refuse_more_than_was_asked(
    before: &OpenFile,
    changed: &ChangedFile,
    place: &EditedPlace,
    facts: &LineFacts,
) -> Result<(), Refusal> {
    let Some(map) = &changed.map else {
        return Ok(());
    };
    let edit = EditMade {
        before,
        after: &changed.file,
        map,
        place,
    };
    refuse_a_changed_value(&edit, facts)?;
    refuse_text_that_lands_elsewhere(&edit, facts)
}
