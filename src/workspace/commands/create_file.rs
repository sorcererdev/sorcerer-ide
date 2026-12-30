//! The `create_file` command of the workspace feature: makes a new file, open and not yet on the
//! disk.

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::{Changes, LastChange};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::node_line::NodeLine;
use crate::workspace::internals::domain::open_file::{OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{
    file_taking_in, look_at_the_disk, refuse_a_file_already_there, tree_of,
};

/// What the caller asks `create_file` to do: make `file`, holding `text` exactly as given, which
/// may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateFileRequest {
    pub file: FilePath,
    pub text: String,
    pub author: Author,
}

/// What a create did: the new file, and the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    /// The file's own node, node 0, whose id names the whole file.
    pub file: NodeLine,
    /// One `FileCreated`, with the version of the text. Before it comes a `FileDeleted` by the disk
    /// when the look at the path closed a file that was gone. After it comes a `FileChanged` where a file
    /// had gone from the path, now or before: from the text that went to this one.
    pub events: Vec<Event>,
}

/// The `create_file` command: makes a new file, open and not yet on the disk.
///
/// 1. Look at the path. A file there is refused as `AlreadyThere`, whether it is on the disk (as
///    text or not) or only open here. A path that is another name for the place it leads to, as
///    through a link, is refused with its own name. A file open here that is gone from the disk,
///    with nothing unsaved, is closed by the look, and its deletion is told of first.
/// 2. Parse the text, refusing one that does not parse cleanly as `BreaksTheParse`. A file of a
///    language with no grammar, such as `notes.txt`, always parses.
/// 3. Keep the file open with nothing on the disk yet. Where a file had gone from the path, the text is
///    the next change from the one that went, by the request's author, so the path has one history. It
///    is diffed over the whole file, and told of by a `FileChanged` after the `FileCreated`.
///
/// Making `src/new.rs` with `fn a() {}` and a line end gives node 0, of kind `file`, on line 1,
/// and one `FileCreated`. `nodes`, `read_node` and `replace_node` work on it at once,
/// `unsaved_files` lists it, `save_file` writes it with its missing folders, and `discard_edits`
/// drops it.
pub fn create_file(workspace: &Workspace, request: &CreateFileRequest) -> Result<Created, Refusal> {
    file_made(workspace, request, BrokenText::IsRefused)
}

/// What becomes of a text that does not parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum BrokenText {
    IsRefused,
    /// The file is made with it, as one node.
    IsTaken,
}

/// The file made as `create_file` says, with a text that does not parse treated as `broken` says.
pub(in crate::workspace) fn file_made(
    workspace: &Workspace,
    request: &CreateFileRequest,
    broken: BrokenText,
) -> Result<Created, Refusal> {
    workspace.change(|open| {
        let looked = look_at_the_disk(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let made = refuse_a_file_already_there(looked.now, &request.file)
            .and_then(|()| made_file(workspace, &looked.open, request, broken));
        Ok(match made {
            Ok(made) => {
                let created = created(&made, taken_in, request);
                let open = looked.open.with(&request.file, made.file);
                Outcome::done(open, created.events.clone(), created)
            }
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// The file as it was made, and the change that led to its text, where a file had gone from its path.
struct Made {
    file: SettledFile,
    change: Option<Event>,
}

/// The file the request describes, with nothing on the disk yet, or why its text is refused. Where a
/// file went from the path, `open` still holds its text, and the new one is the next change from it.
fn made_file(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &CreateFileRequest,
    broken: BrokenText,
) -> Result<Made, Refusal> {
    let text = Text::new(&request.text);
    let made = match open.held(&request.file) {
        Some(went) => changed_from(workspace, went, &text, request),
        None => first_made(workspace, text, open.last_change(&request.file), request),
    };
    match (made.file.tree().parse(), broken) {
        (Parse::Clean, _) | (Parse::Broken, BrokenText::IsTaken) => Ok(made),
        (Parse::Broken, BrokenText::IsRefused) => Err(Refusal::BreaksTheParse),
    }
}

/// `went`, the file that was at the path, changed to `text` by the request's author.
fn changed_from(
    workspace: &Workspace,
    went: &OpenFile,
    text: &Text,
    request: &CreateFileRequest,
) -> Made {
    let changed = file_taking_in(workspace, &request.file, went, text, request.author);
    Made {
        file: changed.file.last_seen_as(LastSeen::NotThereYet),
        change: Some(changed.change.made.event(&request.file)),
    }
}

/// A file that holds `text` and no steps. `last` is the last change to its path, from a file that was
/// renamed to it.
fn first_made(
    workspace: &Workspace,
    text: Text,
    last: LastChange,
    request: &CreateFileRequest,
) -> Made {
    let tree = tree_of(workspace, &request.file, &text);
    let changes = Changes::going_on_from(last);
    Made {
        file: SettledFile::starting_with(text, tree, LastSeen::NotThereYet, changes),
        change: None,
    }
}

/// What the create did: `file` made, after what the look took in.
fn created(made: &Made, taken_in: Vec<Event>, request: &CreateFileRequest) -> Created {
    let created = Event::FileCreated {
        file: request.file.clone(),
        version: made.file.text().version(),
        text: made.file.text().clone(),
        last_change: made.file.changes.last_change(),
        author: request.author,
    };
    let of_the_create = [created].into_iter().chain(made.change.clone());
    Created {
        file: made.file.node_line(0),
        events: taken_in.into_iter().chain(of_the_create).collect(),
    }
}
