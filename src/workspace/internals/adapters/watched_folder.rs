//! The watched folder adapter: what hints to the disk changes port when the core runs. It has the
//! system tell of what happens under the repository's root.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify::event::{AccessKind, AccessMode};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::workspace::internals::ports::disk_changes::DiskChanges;

/// A folder that is watched, with all the folders in it, until this is dropped.
///
/// It only hints that something changed. It names no file, reads none, and does not decide what a change
/// means. So a system that tells of a folder and not of the files in it, or that has lost count and says
/// that anything may have changed, has said enough.
pub struct WatchedFolder {
    /// Held for its end: dropping it stops the system's watcher.
    _watcher: RecommendedWatcher,
}

impl WatchedFolder {
    /// Watches the folder at `root`, and gives a hint to `hints` at each change from now on, such as
    /// `git checkout` rewriting `src/a.rs`. The first hint is given here, once the watch is on: what
    /// changed before is not known. The error is the system's reason why the folder cannot be watched.
    ///
    /// The system tells of a file by its own path, so the root's own path is what `target/` is looked for
    /// in: macOS says `/private/var/x/target` of a root given as `/var/x`. A link inside the root is not
    /// followed, as it may lead out of it; what it leads to inside the root is watched where it is.
    pub fn start(root: &Path, hints: Arc<dyn DiskChanges>) -> Result<WatchedFolder, String> {
        let root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
        let config = Config::default().with_follow_symlinks(false);
        let mut watcher = RecommendedWatcher::new(hint_to(Arc::clone(&hints), &root), config)
            .map_err(|error| error.to_string())?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|error| error.to_string())?;
        hints.hint();
        Ok(WatchedFolder { _watcher: watcher })
    }
}

/// What the system's watcher calls with each thing it tells, on a thread of its own.
fn hint_to(
    hints: Arc<dyn DiskChanges>,
    root: &Path,
) -> impl FnMut(notify::Result<Event>) + Send + 'static {
    let root = root.to_path_buf();
    move |told| {
        if is_a_hint(&root, &told) {
            hints.hint();
        }
    }
}

/// Whether what the system `told` may mean that a file the core holds has changed. Anything does, an error
/// too, but for three things:
///
/// - that a file was only opened, read or closed. Linux tells of that, and a look opens the file it looks
///   at, so the looks would never end. The close of a file that was open for writing is a hint: it is all
///   that Linux tells of a write through a memory map, and no look causes it;
/// - what happens in `target/` alone, where a build writes thousands of files;
/// - what happens in `.git/sorcerer-ide/` alone, where the core itself keeps its documents: each time it
///   wrote them it would look at every file it holds.
fn is_a_hint(root: &Path, told: &notify::Result<Event>) -> bool {
    let Ok(event) = told else {
        return true;
    };
    if event.need_rescan() {
        return true;
    }
    !leaves_the_file_as_it_was(event.kind) && !is_all_in_silent_folders(root, &event.paths)
}

/// Whether each of `paths`, if there are any, is in a folder where nothing that happens is a hint.
fn is_all_in_silent_folders(root: &Path, paths: &[PathBuf]) -> bool {
    let silent = [root.join("target"), root.join(".git").join("sorcerer-ide")];
    let is_silent = |path: &PathBuf| silent.iter().any(|folder| path.starts_with(folder));
    !paths.is_empty() && paths.iter().all(is_silent)
}

/// Whether `kind` is of a file opened, read or closed, and not of one closed by a program that could write.
fn leaves_the_file_as_it_was(kind: EventKind) -> bool {
    kind.is_access() && kind != EventKind::Access(AccessKind::Close(AccessMode::Write))
}
