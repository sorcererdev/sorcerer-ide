//! The `folder` query of the workspace feature: what is in one folder of the repository.

use std::collections::BTreeMap;

use crate::workspace::internals::domain::file_path::Spelling;
use crate::workspace::internals::domain::folder::{
    Entry, FolderPath, ToGit, in_the_order_of_a_tree,
};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::files::files_not_there_yet;

/// The most entries of one folder that are given. A person who looks for one among more finds it by its name.
pub const MOST_ENTRIES: usize = 1_000;

/// What is in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderNow {
    /// The folders first, then the files and the links, each by name in any case. At most 1,000.
    pub entries: Vec<Entry>,
    /// How many more there are.
    pub more: usize,
}

/// The `folder` query: what is in `folder` and no deeper, each with whether Git ignores it. `None` when no folder is
/// there: nothing, or a file.
///
/// `src` with a folder `kernel` and a file `lib.rs` gives those two. A file that was made and is not saved is in its
/// folder too, and so is a folder that only such a file has. Nothing named `.git` is given, and a link is named with where
/// it leads and never followed. So a folder that is asked for through a link is refused with its own path, as a file is.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn folder(workspace: &Workspace, folder: &FolderPath) -> Result<Option<FolderNow>, Refusal> {
    let entries = every_entry(workspace, folder)?;
    Ok(entries.map(|entries| {
        let (entries, more) = in_the_order_of_a_tree(entries, MOST_ENTRIES);
        FolderNow { entries, more }
    }))
}

/// All that is in `folder`, in no order, however many there are.
pub(in crate::workspace) fn every_entry(
    workspace: &Workspace,
    folder: &FolderPath,
) -> Result<Option<Vec<Entry>>, Refusal> {
    // They come first: a file that is saved meanwhile is then in both, and not in neither.
    let open = workspace.open.now()?;
    if is_beneath_a_file(workspace, folder)? {
        return Ok(None);
    }
    let on_the_disk = entries_on_the_disk(workspace, folder)?;
    let not_there_yet = entries_not_there_yet(&open, folder);
    if on_the_disk.is_none() && not_there_yet.is_empty() {
        return Ok(None);
    }
    let mut entries = on_the_disk.unwrap_or_default();
    let is_new = |new: &Entry| entries.iter().all(|entry| entry.name != new.name);
    let new: Vec<Entry> = not_there_yet.into_iter().filter(is_new).collect();
    entries.extend(new);
    Ok(Some(entries))
}

/// Whether a part of the path before its last is a file, so that no folder can be there. A path that is not the folder's
/// own spelling is refused.
fn is_beneath_a_file(workspace: &Workspace, folder: &FolderPath) -> Result<bool, Refusal> {
    let Some(path) = folder.below_the_root() else {
        return Ok(false);
    };
    let spelling = workspace.files.spelling(path);
    let spelling = spelling.map_err(|message| not_given(folder, message))?;
    if matches!(spelling, Spelling::NotInAFolder { .. }) {
        return Ok(true);
    }
    path.check_spelling(spelling).map(|()| false)
}

fn entries_on_the_disk(
    workspace: &Workspace,
    folder: &FolderPath,
) -> Result<Option<Vec<Entry>>, Refusal> {
    let entries = workspace.files.folder(folder);
    entries.map_err(|message| not_given(folder, message))
}

/// What only the open files made here and not saved yet have in `folder`, one for each name.
fn entries_not_there_yet(open: &OpenFiles, folder: &FolderPath) -> Vec<Entry> {
    let mut by_name = BTreeMap::new();
    for file in files_not_there_yet(open) {
        if let Some((name, is)) = folder.entry_with(&file) {
            by_name.entry(name.to_string()).or_insert(is);
        }
    }
    let entries = by_name.into_iter().map(|(name, is)| Entry {
        name,
        is,
        to_git: ToGit::Kept,
    });
    entries.collect()
}

/// The disk could not say what is in `folder`, for the reason in `message`.
fn not_given(folder: &FolderPath, message: String) -> Refusal {
    match folder.below_the_root() {
        Some(path) => Refusal::Disk {
            file: path.clone(),
            message,
        },
        None => Refusal::FilesNotListed { message },
    }
}
