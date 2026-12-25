//! The `create_file` command of the workspace feature: makes a new file, open and not yet on the
//! disk.

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::last_seen::LastSeen;
use crate::workspace::internals::domain::node_line::NodeLine;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::steps::Steps;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, look_at_the_disk, tree_of};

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
    /// One `FileCreated`, with the version of the text.
    pub events: Vec<Event>,
}

/// The `create_file` command: makes a new file, open and not yet on the disk.
///
/// 1. Look at the path. A file there is refused as `AlreadyThere`, whether it is on the disk (as
///    text or not) or only open here. A path that is another name for the place it leads to, as
///    through a link, is refused with its own name.
/// 2. Parse the text, refusing one that does not parse cleanly as `BreaksTheParse`. A file of a
///    language with no grammar, such as `notes.txt`, always parses.
/// 3. Keep the file open with nothing on the disk yet.
///
/// Making `src/new.rs` with `fn a() {}` and a line end gives node 0, of kind `file`, on line 1,
/// and one `FileCreated`. `nodes`, `read_node` and `replace_node` work on it at once,
/// `unsaved_files` lists it, `save_file` writes it with its missing folders, and `discard_edits`
/// drops it.
pub fn create_file(workspace: &Workspace, request: &CreateFileRequest) -> Result<Created, Refusal> {
    workspace.open.change(|open| {
        let looked = look_at_the_disk(workspace, open, &request.file);
        let made = refuse_a_file_already_there(looked.now, &request.file)
            .and_then(|()| new_file(workspace, request));
        Ok(match made {
            Ok(file) => {
                let created = created(&file, request);
                (looked.open.with(&request.file, file), Ok(created))
            }
            Err(refusal) => (looked.open, Err(refusal)),
        })
    })
}

/// Goes on only when the look found no file at `path`. A look refused for another reason, such as
/// a path through a link, is refused for that reason.
fn refuse_a_file_already_there(
    looked: Result<FileNow, Refusal>,
    path: &FilePath,
) -> Result<(), Refusal> {
    match looked {
        Err(Refusal::NoSuchFile { .. }) => Ok(()),
        Ok(_) | Err(Refusal::NotUtf8 { .. }) => Err(Refusal::AlreadyThere { file: path.clone() }),
        Err(refusal) => Err(refusal),
    }
}

/// The file the request describes, with nothing on the disk yet and no steps, or why its text is
/// refused.
fn new_file(workspace: &Workspace, request: &CreateFileRequest) -> Result<OpenFile, Refusal> {
    let text = Text::new(&request.text);
    let tree = tree_of(workspace, &request.file, &text);
    if tree.parse() == Parse::Broken {
        return Err(Refusal::BreaksTheParse);
    }
    Ok(OpenFile {
        disk: LastSeen::NotThereYet,
        steps: Steps::starting_at(text.version()),
        text,
        tree,
    })
}

fn created(file: &OpenFile, request: &CreateFileRequest) -> Created {
    let event = Event::FileCreated {
        file: request.file.clone(),
        version: file.text.version(),
        author: request.author,
    };
    Created {
        file: file.node_line(0),
        events: vec![event],
    }
}
