//! The `open_lines` command of the workspace feature: opens a file and measures the whole lines of
//! one of its nodes in it.

use crate::workspace::commands::settle::settle_before_the_lock;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::whole_lines::WholeLines;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::look_and_settle;
use crate::workspace::queries::whole_lines::{WholeLinesRequest, lines_of_the_node};

/// The whole lines of a node, and the text they are measured in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinesOpened {
    pub lines: WholeLines,
    /// The text of the file, at the version of `lines`.
    pub text: FileText,
}

/// The `open_lines` command: opens a file and measures the whole lines of one of its nodes in it,
/// as the query `whole_lines` does, for a caller that goes on following those lines.
///
/// The file stays open, so the next change of the disk is a change to the text these lines are in,
/// and is announced once a command looks. A file that is not open has no text to compare the disk
/// with. The lines are measured in the very text that is kept, whatever the disk does meanwhile.
///
/// `now` in version A of `src/platform/adapters/fixed_clock.rs` gives lines 35 to 37. With `at`
/// then renamed on the disk, the next command on the file announces the change from A by the disk.
///
/// It refuses what `whole_lines` refuses. A file that was not open then stays closed, and one that
/// was open keeps what the look took in from the disk.
pub fn open_lines(
    workspace: &Workspace,
    request: &WholeLinesRequest,
) -> Result<LinesOpened, Refusal> {
    settle_before_the_lock(workspace, &request.file)?;
    workspace.change(|open| {
        let looked = look_and_settle(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let measured = looked.now.and_then(|now| {
            let named = now.file.unchanged_node(&request.node)?;
            let lines = lines_of_the_node(workspace, &now.file, &request.file, named)?;
            Ok((now.file, lines))
        });
        Ok(match measured {
            Ok((file, lines)) => {
                let text = FileText::of(&file);
                let open = looked.open.with(&request.file, file);
                Outcome::done(open, taken_in, LinesOpened { lines, text })
            }
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}
