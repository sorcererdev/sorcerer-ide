//! The `replace_node` command of the workspace feature: replaces the text of one node, refusing
//! the change when the node changed since its author read it.

use crate::kernel::carry::Map;
use crate::kernel::diff::diff_within;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::node_now::NodeNow;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::steps::Checked;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{FileNow, look_at_the_disk, tree_of};

/// What the caller asks `replace_node` to do: put `text` in place of the node of `file` that
/// `node` names, as `author` read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceNodeRequest {
    pub file: FilePath,
    pub node: HeldNode,
    pub text: String,
    pub author: Author,
}

/// What a replace did: the node in the new version, and the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    /// The node the kernel paired with the one replaced, in the new version, so the author can
    /// go on without reading again. `None` when it paired with nothing, as when a function is
    /// replaced by two: the change is made all the same.
    pub node: Option<NodeNow>,
    /// One `FileChanged`, from the old version to the new, after the change taken in from the
    /// disk first, if the disk had moved under a file with nothing unsaved.
    pub events: Vec<Event>,
}

/// The `replace_node` command: replaces the text of one node, refusing the change when the node
/// changed since its author read it.
///
/// 1. Take the file as it is now, after a look at the disk; the first command that touches a
///    file opens it. What the look took in (a change on the disk, a file gone) is kept even when
///    the replace is then refused.
/// 2. Follow the held id to the node it names now (see `Steps::check`), refusing it when the
///    node is gone, changed or followed by a guess, and refusing empty text.
/// 3. Replace the node's bytes, diffing inside them only, and parse the new text, refusing it
///    when it breaks a clean parse.
/// 4. Keep the new file with one more step, and give back the node in the new version.
///
/// In §5.4, `now` read at `106@5613ed51.76887934` in version A, after `at` was renamed (version
/// B), lands on 107, exact, with the hash unchanged. Its 53 bytes, 1002 to 1055, become the 79
/// bytes of the commented `now`, and the reply names node 107 of the new version. The same A id
/// sent again is refused: node 107 now has another hash. Had `at` been renamed on the disk
/// instead (version D), the A id would be refused with "read again", and D kept.
///
/// Commands run one at a time; a refused one changes nothing but what it took in from the disk.
pub fn replace_node(
    workspace: &Workspace,
    request: &ReplaceNodeRequest,
) -> Result<Replaced, Refusal> {
    workspace.open.change(|open| {
        let looked = look_at_the_disk(workspace, open, &request.file);
        let replaced = looked
            .now
            .and_then(|now| file_with_the_node_replaced(workspace, now, request));
        Ok(match replaced {
            Ok(replaced) => replaced.into_open_files_and_reply(&looked.open, request),
            Err(refusal) => (looked.open, Err(refusal)),
        })
    })
}

/// Where the node the request names is now, or why it cannot be replaced.
fn node_to_replace(file: &OpenFile, request: &ReplaceNodeRequest) -> Result<u32, Refusal> {
    let position = match file.steps.check(&request.node, &file.tree) {
        Checked::Same(position) => position,
        Checked::Changed(position) => {
            let now = file.node_now(position);
            return Err(Refusal::NodeChanged { now });
        }
        Checked::Refused(refusal) => return Err(refusal),
    };
    if request.text.is_empty() {
        return Err(Refusal::EmptyText);
    }
    Ok(position)
}

/// The file after the change, the node the replaced one became in it, if any, and the events.
struct FileReplaced {
    file: OpenFile,
    node: Option<u32>,
    events: Vec<Event>,
}

/// The file now with the node the request names replaced by its text. The diff is confined to
/// the node's bytes, so every other byte is kept exactly, `\r\n` line ends included.
fn file_with_the_node_replaced(
    workspace: &Workspace,
    now: FileNow,
    request: &ReplaceNodeRequest,
) -> Result<FileReplaced, Refusal> {
    let file = &now.file;
    let position = node_to_replace(file, request)?;
    let applied = text_with_the_node_replaced(file, position, &request.text);
    let tree = tree_of(workspace, &request.file, &applied.text);
    if file.tree.parse() == Parse::Clean && tree.parse() == Parse::Broken {
        return Err(Refusal::BreaksTheParse);
    }
    let changed = file.changed(applied, tree, request.author);
    let events = events_of(now.taken_in, file, &changed.file, request);
    Ok(FileReplaced {
        node: node_after(changed.map.as_deref(), position),
        file: changed.file,
        events,
    })
}

fn text_with_the_node_replaced(file: &OpenFile, position: u32, text: &str) -> Applied {
    let range = file.tree.nodes()[position as usize].range.clone();
    let change = diff_within(&file.text, range, text)
        .expect("a node's bytes lie inside its text, on character boundaries");
    Kept::of_change(&file.text, &change).expect("a diff of the text applies to the text")
}

/// The change the look took in from the disk, if any, then this replace's.
fn events_of(
    taken_in: Option<Event>,
    old: &OpenFile,
    new: &OpenFile,
    request: &ReplaceNodeRequest,
) -> Vec<Event> {
    let replaced = Event::FileChanged {
        file: request.file.clone(),
        old: old.text.version(),
        new: new.text.version(),
        author: request.author,
    };
    taken_in.into_iter().chain([replaced]).collect()
}

/// Where the node at `position` went. Without a map only the file node is followed, since the
/// file node is always the file node; it is the only node a broken file has.
fn node_after(map: Option<&Map>, position: u32) -> Option<u32> {
    match map {
        Some(map) => map.new_of(position).map(|pair| pair.new),
        None => (position == 0).then_some(0),
    }
}

impl FileReplaced {
    /// The open files with the new file in its place, and the reply.
    fn into_open_files_and_reply(
        self,
        open: &OpenFiles,
        request: &ReplaceNodeRequest,
    ) -> (OpenFiles, Result<Replaced, Refusal>) {
        let reply = Replaced {
            node: self.node.map(|position| self.file.node_now(position)),
            events: self.events,
        };
        (open.with(&request.file, self.file), Ok(reply))
    }
}
