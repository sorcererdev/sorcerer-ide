//! The `hold_file` command of the workspace feature: holds a file so that its changes are announced, also
//! when it is not there.

use crate::kernel::text::Text;
use crate::workspace::internals::domain::changes::Changes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::{Edits, LastSeen};
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{look_at_the_disk, tree_of};

/// The `hold_file` command: holds the file at `file`, so that its changes are announced from now on. It is
/// for a caller that knows the file from before, and has to hear of it also when it is not there now.
///
/// - One that is there is opened as it is on the disk.
/// - One that is not UTF-8 text is held as such, closed to everyone, with an empty text.
/// - Any other that cannot be had, such as one that is gone, is held as gone, in the same way.
/// - One that is held already stays as the look at the disk leaves it, with its unsaved edits.
///
/// With `src/a.rs` held while it is gone, a command that names it is still refused as `NoSuchFile`. Once a
/// checkout brings it back, the next look announces one `FileChanged` by the disk, from the empty text to
/// the one there now.
///
/// It is refused only when the workspace is closed.
pub fn hold_file(workspace: &Workspace, file: &FilePath) -> Result<(), Refusal> {
    workspace.change(|open| {
        let looked = look_at_the_disk(workspace, open, file);
        let taken_in = looked.events_taken_in();
        let held = if looked.open.held(file).is_some() {
            looked.open
        } else {
            let newly_held = match looked.now {
                Ok(now) => now.file,
                Err(refusal) => closed_with_no_text(workspace, &looked.open, file, &refusal),
            };
            looked.open.with(file, newly_held)
        };
        Ok(Outcome::done(held, taken_in, ()))
    })
}

/// The file at `path` closed to everyone, with an empty text. `refusal` is why it cannot be had.
fn closed_with_no_text(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
    refusal: &Refusal,
) -> OpenFile {
    let seen = match refusal {
        Refusal::NotUtf8 { .. } => LastSeen::NotText,
        _ => LastSeen::Gone(Edits::AllSaved),
    };
    let text = Text::new("");
    let tree = tree_of(workspace, path, &text);
    let changes = Changes::going_on_from(open.last_change(path));
    SettledFile::starting_with(text, tree, seen, changes).into()
}
