//! The watched folder adapter: what fills the queue of the disk changes port when the core runs. It
//! has the system tell which files change under the repository's root.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::workspace::internals::adapters::queued_disk_changes::QueuedDiskChanges;
use crate::workspace::internals::domain::file_path::FilePath;

/// A folder that is watched, with all the folders in it, until this is dropped.
///
/// It decides nothing about a file: it queues the path of each one that changed, and also of a folder,
/// which the feature drops as it drops every path that is not of an open file. What it does not know it
/// does not make up: a system that lost count, or that tells only of the folder a file was in, leaves
/// that file untold.
pub struct WatchedFolder {
    /// Held for its end: dropping it stops the system's watcher.
    _watcher: RecommendedWatcher,
}

impl WatchedFolder {
    /// Watches the folder at `root`, and queues each path that changes from now on in `queue`. With
    /// `git checkout` rewriting `src/a.rs`, the queue gets `src/a.rs`. The error is the system's reason
    /// why the folder cannot be watched.
    ///
    /// The system tells of a file by its own path, so the root's own path is what is cut off: macOS says
    /// `/private/var/x/src/a.rs` of a root given as `/var/x`. A link inside the root is not followed, as
    /// it may lead out of it; what it leads to inside the root is watched where it is.
    pub fn start(root: &Path, queue: Arc<QueuedDiskChanges>) -> Result<WatchedFolder, String> {
        let root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
        let config = Config::default().with_follow_symlinks(false);
        let mut watcher = RecommendedWatcher::new(queue_in(queue, &root), config)
            .map_err(|error| error.to_string())?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|error| error.to_string())?;
        Ok(WatchedFolder { _watcher: watcher })
    }
}

/// What the system's watcher calls with each thing it tells, on a thread of its own.
fn queue_in(
    queue: Arc<QueuedDiskChanges>,
    root: &Path,
) -> impl FnMut(notify::Result<Event>) + Send + 'static {
    let root = root.to_path_buf();
    move |told| {
        // An error names no file that changed, and nobody could be told of it here.
        if let Ok(event) = told {
            files_changed(&root, &event).for_each(|file| queue.changed(file));
        }
    }
}

/// The files that `event` says changed. None when it says that a file was only opened, read or closed:
/// Linux tells of that too, and the look at a changed file opens it, so the looks would never end. A
/// write is told of by itself, before the file is closed.
fn files_changed<'a>(root: &'a Path, event: &'a Event) -> impl Iterator<Item = FilePath> + 'a {
    let changed: &[_] = if event.kind.is_access() {
        &[]
    } else {
        &event.paths
    };
    changed.iter().filter_map(|path| file_under(root, path))
}

/// The file at `path` as it is named from `root`, or `None` when it is not one the core is to hear of:
/// anything under `target/`, where a build writes thousands, and any path that is no `FilePath`, such as
/// the root itself, one into `.git` or one that is not UTF-8.
fn file_under(root: &Path, path: &Path) -> Option<FilePath> {
    let under = path.strip_prefix(root).ok()?;
    let parts: Vec<&str> = under.iter().map(OsStr::to_str).collect::<Option<_>>()?;
    if parts.first() == Some(&"target") {
        return None;
    }
    FilePath::new(&parts.join("/")).ok()
}
