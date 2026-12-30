//! The `open_lines` command of the workspace feature: opens a file and measures the whole lines of
//! one of its nodes in it.

use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::whole_lines::WholeLines;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::look_in_nodes;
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
/// It refuses what `whole_lines` refuses, but for the file's own node while typed edits leave the text
/// broken: with `(` typed into version A that is lines 1 to 38, and the edits go on waiting. A node
/// inside such a file is refused as `NotParsing`. When it refuses, a file that was not open stays
/// closed, and one that was open keeps what the look took in from the disk.
pub fn open_lines(
    workspace: &Workspace,
    request: &WholeLinesRequest,
) -> Result<LinesOpened, Refusal> {
    opened_and_measured(workspace, &request.file, |in_nodes| {
        let named = in_nodes.unchanged_node(&request.node, &request.file)?;
        lines_of_the_node(workspace, in_nodes.file(), &request.file, named)
    })
}

/// Opens the file at `path`, and gives the lines that `measured` finds in it. The file stays open, but where that
/// refuses and it was not open before.
pub(super) fn opened_and_measured(
    workspace: &Workspace,
    path: &FilePath,
    measured: impl Fn(&FileInNodes) -> Result<WholeLines, Refusal>,
) -> Result<LinesOpened, Refusal> {
    workspace.change_worked_out_ahead(path, |open| {
        let looked = look_in_nodes(workspace, open, path);
        let taken_in = looked.events_taken_in();
        let opened = looked.now.and_then(|now| {
            let opened = LinesOpened {
                lines: measured(&now.file)?,
                text: FileText::of(now.file.file()),
            };
            Ok((now.file, opened))
        });
        Ok(match opened {
            Ok((file, opened)) => {
                let open = kept_open(&looked.open, path, file);
                Outcome::done(open, taken_in, opened)
            }
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// The files `open` with the one at `path` open too. One that typing broke is open already, and stays as
/// it is there: its one node is not to be kept (see `FileInNodes::into_file`).
fn kept_open(open: &OpenFiles, path: &FilePath, in_nodes: FileInNodes) -> OpenFiles {
    match in_nodes {
        FileInNodes::Settled(file) => open.with(path, file),
        FileInNodes::TypedBroken { .. } => open.clone(),
    }
}
