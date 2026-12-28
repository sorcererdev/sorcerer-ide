//! The `replace_node` command of the workspace feature: replaces the text of one node, refusing
//! the change when the node changed since its author read it.

use crate::kernel::carry::Map;
use crate::kernel::diff::diff_within;
use crate::kernel::kept::Kept;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::edited_place::{EditedPlace, PlannedEdit};
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::HeldNode;
use crate::workspace::internals::domain::node_now::NodeNow;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::unit::node_stood_for;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_after::file_after;
use crate::workspace::queries::file_now::FileNow;
use crate::workspace::queries::file_settled::look_in_nodes;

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
///    the replace is then refused. So are the nodes of the text as typed (see `look_in_nodes`).
///    A file that typed edits broke is one node, and its edits go on waiting unless the replace is
///    made.
/// 2. Follow the held id to the node it names now (see `FileInNodes::unchanged_node`), refusing
///    it when the node is gone, changed or followed by a guess, and refusing empty text.
/// 3. Replace the node's bytes, diffing inside them only, and parse the new text, refusing it
///    when it breaks a clean parse, would change a value beside the node, or would land in another
///    place (see `file_after`).
/// 4. Keep the new file with one more step, and give back the node in the new version.
///
/// In §5.4, `now` read at `106@5613ed51.76887934` in version A, after `at` was renamed (version
/// B), lands on 107, exact, with the hash unchanged. Its 53 bytes, 1002 to 1055, become the 79
/// bytes of the commented `now`, and the reply names node 107 of the new version. The same A id
/// sent again is refused: node 107 now has another hash. Had `at` been renamed on the disk
/// instead (version D), the A id would be refused with "read again", and D kept.
///
/// With `(` typed into version A nothing inside can be named, and the file is mended by a replace of its
/// own node with version C: 118 nodes, of which only ids read from then on are good. The new text may
/// be broken too, and the file is then one node still. Had the person typed on since the id was read,
/// the replace is refused as `NodeChanged`.
///
/// A refused command changes nothing but what it took in from the disk. The command is worked out before
/// it takes the lock, and again when the file changed meanwhile (see `Workspace::change_worked_out_ahead`).
pub fn replace_node(
    workspace: &Workspace,
    request: &ReplaceNodeRequest,
) -> Result<Replaced, Refusal> {
    workspace.change_worked_out_ahead(&request.file, |open| {
        let looked = look_in_nodes(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let replaced = looked
            .now
            .and_then(|now| file_with_the_node_replaced(workspace, now, request));
        Ok(match replaced {
            Ok(replaced) => replaced.into_outcome(&looked.open, request),
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// Where the node the request names is now, or why it cannot be replaced.
fn node_to_replace(file: &FileInNodes, request: &ReplaceNodeRequest) -> Result<u32, Refusal> {
    let position = file.unchanged_node(&request.node, &request.file)?;
    if request.text.is_empty() {
        return Err(Refusal::EmptyText);
    }
    Ok(position)
}

/// The file after the change, the node the replaced one became in it, if any, and the events.
struct FileReplaced {
    file: SettledFile,
    node: Option<u32>,
    events: Vec<Event>,
}

/// The file now with the node the request names replaced by its text. The diff is confined to
/// the node's bytes, so every other byte is kept exactly, `\r\n` line ends included.
fn file_with_the_node_replaced(
    workspace: &Workspace,
    now: FileNow<FileInNodes>,
    request: &ReplaceNodeRequest,
) -> Result<FileReplaced, Refusal> {
    let position = node_to_replace(&now.file, request)?;
    let now = FileNow {
        file: now.file.into_file(),
        taken_in: now.taken_in,
        disk: now.disk,
    };
    let edit = replacement_of_the_node(&now.file, position, &request.text);
    let after = file_after(workspace, &request.file, now, edit, request.author)?;
    Ok(FileReplaced {
        node: node_after(after.map.as_deref(), position),
        file: after.file,
        events: after.events,
    })
}

/// The edit of the node's bytes. Its place is named by the node it stands for (see
/// `node_stood_for`): the only pair of a mapping may become a list, and the mapping is then gone.
fn replacement_of_the_node(file: &SettledFile, position: u32, text: &str) -> PlannedEdit {
    let range = file.tree().nodes()[position as usize].range.clone();
    let change = diff_within(file.text(), range.clone(), text)
        .expect("a node's bytes lie inside its text, on character boundaries");
    let applied =
        Kept::of_change(file.text(), &change).expect("a diff of the text applies to the text");
    PlannedEdit {
        change,
        applied,
        place: EditedPlace {
            put_in: range.start..range.start + text.len(),
            taken_out: range,
            node: node_stood_for(file, position),
        },
    }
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
    /// The open files with the new file in its place, the events and the reply.
    fn into_outcome(self, open: &OpenFiles, request: &ReplaceNodeRequest) -> Outcome<Replaced> {
        let reply = Replaced {
            node: self.node.map(|position| self.file.node_now(position)),
            events: self.events,
        };
        let open = open.with(&request.file, self.file);
        Outcome::done(open, reply.events.clone(), reply)
    }
}
