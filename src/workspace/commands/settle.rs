//! The `settle` command of the workspace feature: makes the nodes of a file those of its text
//! again, after typed edits, which are not parsed.

use crate::kernel::text::Text;
use crate::kernel::tree::{Parse, Tree};
use crate::workspace::internals::domain::author::Event;
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::{TRIES_BEFORE_THE_LOCK, Workspace};
use crate::workspace::queries::file_now::tree_of;

/// What became of a file's typed edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// The file has the nodes of its text, and ids read before the edits are followed over them.
    Recorded,
    /// No typed edit waited: the file is not open, or its nodes are those of its text already.
    NothingToSettle,
    /// The text that was parsed is broken. Nothing was recorded.
    NotParsing,
    /// The text was changed while it was parsed. Nothing was recorded.
    TextMovedOn,
}

/// The `settle` command: makes the nodes of a file those of its text again, after typed edits, which
/// are not parsed.
///
/// 1. Take the text as held, if typed edits wait in it. The disk is not looked at.
/// 2. Parse it with no lock held, so that typing goes on meanwhile.
/// 3. If the file still has that text, record one step from the version before the edits to this
///    one, by the author who typed last (see `OpenFile::settled_at`).
///
/// With `(` and `)` typed after `self.time` in version A, the step is from A to C, and B, which does
/// not parse, is never recorded. An id of `now` read in A is then refused as `NodeChanged`, and one
/// of `at` is let through. After `(` alone the answer is `NotParsing`, and the edit goes on waiting.
///
/// Settling changes no text, so it has no number. When it answers `Recorded` it announces one
/// `FileSettled`, with the version of the nodes it recorded; else nothing. It is refused only when
/// the workspace is closed.
pub fn settle(workspace: &Workspace, file: &FilePath) -> Result<Settled, Refusal> {
    let Some(text) = text_not_settled(workspace, file)? else {
        return Ok(Settled::NothingToSettle);
    };
    let tree = tree_of(workspace, file, &text);
    match tree.parse() {
        Parse::Broken => Ok(Settled::NotParsing),
        Parse::Clean => record(workspace, file, tree),
    }
}

/// Settles what was typed in the file before a command that cannot be worked out ahead takes the lock
/// (see `Workspace::change_worked_out_ahead`; `delete_file` is the one there is), so that a key does
/// not wait for that parse.
///
/// A key typed during the parse makes it one of an older text, so the file is settled again, at most 3
/// times in all: somebody who types faster than the file is parsed does not hold the command up for
/// longer. What is still not settled then, the command parses under the lock (see `look_in_nodes`): so
/// it does with a text that is broken, of which nothing is recorded here.
///
/// It is refused only when the workspace is closed.
pub(in crate::workspace) fn settle_before_the_lock(
    workspace: &Workspace,
    file: &FilePath,
) -> Result<(), Refusal> {
    for _ in 0..TRIES_BEFORE_THE_LOCK {
        if settle(workspace, file)? != Settled::TextMovedOn {
            break;
        }
    }
    Ok(())
}

/// The text of the file when typed edits wait in it, or `None`.
///
/// It is read under the command lock. A change is announced a moment before the open files have it,
/// so a caller that settles because it was told of an edit could else find the text before that edit.
fn text_not_settled(workspace: &Workspace, file: &FilePath) -> Result<Option<Text>, Refusal> {
    workspace.change(|open| {
        let waiting = open.get(file).filter(|held| !held.is_settled());
        let text = waiting.map(|held| held.text().clone());
        Ok(Outcome::done(open.clone(), Vec::new(), text))
    })
}

/// Settles the file at `tree`, unless it no longer has the text that `tree`, a clean one, is of.
fn record(workspace: &Workspace, file: &FilePath, tree: Tree) -> Result<Settled, Refusal> {
    let version = tree.version();
    workspace.change(|open| {
        let (open, settled) = settled_in(open, file, tree);
        let recorded = (settled == Settled::Recorded).then(|| Event::FileSettled {
            file: file.clone(),
            version,
        });
        Ok(Outcome::done(open, recorded.into_iter().collect(), settled))
    })
}

fn settled_in(open: &OpenFiles, file: &FilePath, tree: Tree) -> (OpenFiles, Settled) {
    let of_the_text = open
        .get(file)
        .filter(|held| held.text().version() == tree.version());
    let Some(held) = of_the_text else {
        return (open.clone(), Settled::TextMovedOn);
    };
    if held.is_settled() {
        return (open.clone(), Settled::NothingToSettle);
    }
    match held.settled_at(tree) {
        FileInNodes::Settled(settled) => (open.with(file, settled), Settled::Recorded),
        FileInNodes::TypedBroken { .. } => (open.clone(), Settled::NotParsing),
    }
}
