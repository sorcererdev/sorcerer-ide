//! The `look_again` command of the workspace feature: has every held file looked at on the disk once more.

use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `look_again` command: says that the disk may have changed, so that every held file is looked at
/// once more. A person who comes back to a window may have changed files elsewhere, and no watcher is sure
/// to have told of it.
///
/// It looks at nothing itself, and returns at once. It gives the same hint as the watcher of the folder:
/// whoever waits on `Announced::wait` wakes, and calls `take_in_from_disk` until no file is left. So with
/// `src/a.rs` open and changed on the disk, its `FileChanged` is announced a moment after this has returned.
///
/// It is refused only when the workspace is closed.
pub fn look_again(workspace: &Workspace) -> Result<(), Refusal> {
    workspace.change(|open| {
        workspace.disk_changes.hint();
        Ok(Outcome::done(open.clone(), Vec::new(), ()))
    })
}
