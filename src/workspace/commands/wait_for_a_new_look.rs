//! The `wait_for_a_new_look` command of the workspace feature: has every held file looked at on the disk once more, and
//! waits for the end of that.

use crate::workspace::main::Workspace;

/// The `wait_for_a_new_look` command: gives the hint that `look_again` gives, and blocks until a round of looks that began
/// after it has ended. So with `src/a.rs` held and written by `cargo fmt` a moment ago, the core has the text of the disk
/// once this has returned, unless the file has unsaved edits. It is for an agent that searches; no window and no key waits
/// like this, and no lock is held meanwhile.
///
/// It looks at nothing itself: whoever waits on `Announced::wait` does, with `take_in_from_disk`. It returns at once when
/// nobody listens to the announcements any more, and never while somebody does who calls no `take_in_from_disk`.
pub fn wait_for_a_new_look(workspace: &Workspace) {
    workspace.disk_changes.wait_for_a_new_round();
}
