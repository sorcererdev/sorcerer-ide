//! The `open_whole_file` command of the workspace feature: opens a file and measures the whole of it, as it is now.

use crate::workspace::commands::open_lines::{LinesOpened, opened_and_measured};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::whole_lines::WholeLines;
use crate::workspace::main::Workspace;

/// The `open_whole_file` command: opens a file and measures the whole of it, as it is now. It does for a caller that names
/// no node what `open_lines` does for the file's own node.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` gives lines 1 to 38. No id is read before, so none can be out of
/// date: an agent that changes the file meanwhile makes no refusal. A file that does not parse is given too. One that is
/// not there, or is no text, is refused and stays closed.
pub fn open_whole_file(workspace: &Workspace, file: &FilePath) -> Result<LinesOpened, Refusal> {
    opened_and_measured(workspace, file, |in_nodes| {
        Ok(WholeLines::of_the_file(in_nodes.file()))
    })
}
