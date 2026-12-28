//! The `insert_node` command of the workspace feature: puts new code beside a node, on lines of
//! its own.

use crate::workspace::commands::settle::settle_before_the_lock;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::held_node::Beside;
use crate::workspace::internals::domain::insertion::Insertion;
use crate::workspace::internals::domain::node_line::NodeLine;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::spacing::least_gap;
use crate::workspace::internals::domain::unit::{node_led_by, node_stood_for, unit_of};
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_after::file_after;
use crate::workspace::queries::file_now::FileNow;
use crate::workspace::queries::file_settled::look_and_settle;

/// What the caller asks `insert_node` to do: put `text` in `file` at the place `beside` names, as
/// `author` read it. White space at either end of `text` (a space, a tab, a line end) is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertNodeRequest {
    pub file: FilePath,
    pub beside: Beside,
    pub text: String,
    pub author: Author,
}

/// What an insert did: the text as it landed, the nodes it made, and the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inserted {
    /// The first and last lines of the text, counted from 1, both included. The blank lines put
    /// in around it are left out.
    pub lines: (usize, usize),
    /// Those lines as they landed, the indent of the first included, with no final line end. Only
    /// the first line is indented to fit, so the author sees here how the others stand.
    pub text: String,
    /// The outermost new nodes: for a test, its `#[test]` and its function.
    pub nodes: Vec<NodeLine>,
    /// One `FileChanged`, from the old version to the new, after the change taken in from the
    /// disk first, if the disk had moved under a file with nothing unsaved.
    pub events: Vec<Event>,
}

/// The `insert_node` command: puts new code beside a node, on lines of its own.
///
/// 1. Take the file as it is now, after a look at the disk. What the look took in is kept even
///    when the insert is then refused. So are the nodes of the text as typed (see
///    `look_and_settle`): a text that typed edits broke is refused as `NotParsing`.
/// 2. Follow the held id to the node it names now, refusing it when the node is gone or was
///    followed by a guess. A node whose text changed inside is still a place: an insert
///    overwrites nothing.
/// 3. Find the lines the node stands on with its attributes and comments (see `unit_of`),
///    refusing the file's root and a node that shares a line, and then an empty text. A node that
///    is all of its parent stands for it (see `node_stood_for`), as an `if_expression` does for
///    its `expression_statement`, so the text lands above that statement's attribute too. An
///    attribute or comment that leads the node below it stands for that node (see `node_led_by`).
/// 4. Put the text on new lines above or below them, with the node's indent and spacing (see
///    `Insertion`), and parse, refusing a text that breaks a clean parse, that would change a value
///    beside it, or that would land in another place (see `file_after`).
/// 5. Keep the new file with one more step, and give back the nodes that landed.
///
/// In step 1 of §2, a test of 7 lines goes in after `113@f5742195.5ba67b5e`, the second test of
/// `tests/clock.rs`. It lands on lines 37 to 43, one blank line below that test, as two nodes:
/// `185@6710f452.0010e6bb`, its `#[test]`, and `188@6710f452.27c6dc82`, its function. The third
/// test, read as node 188 in version A, is now node 234 with the same hash, and its old id can
/// still be used.
///
/// `after` the `#[test]` above the third test, node 185 of version A, is the same place as `after`
/// that test, node 188: the text lands below the function. Directly below the `#[test]` it would
/// take the attribute over, and the third test would no longer be one. `before` either of the two
/// lands above the `#[test]`.
///
/// Had the body of the second test been replaced first (its `block`, a node inside it), its id
/// from version A would still be accepted, and the new test would land below the new body. Had
/// the whole function been replaced, that id would be refused with "read again": what became of a
/// replaced node is worked out by a diff, which is a guess. The id `replace_node` gave back is
/// then the one to use.
pub fn insert_node(
    workspace: &Workspace,
    request: &InsertNodeRequest,
) -> Result<Inserted, Refusal> {
    settle_before_the_lock(workspace, &request.file)?;
    workspace.change(|open| {
        let looked = look_and_settle(workspace, open, &request.file);
        let taken_in = looked.events_taken_in();
        let inserted = looked
            .now
            .and_then(|now| file_with_the_text_inserted(workspace, now, request));
        Ok(match inserted {
            Ok((file, inserted)) => {
                let open = looked.open.with(&request.file, file);
                Outcome::done(open, inserted.events.clone(), inserted)
            }
            Err(refusal) => Outcome::refused(looked.open, taken_in, refusal),
        })
    })
}

/// The file now with the request's text in its place, and the reply.
fn file_with_the_text_inserted(
    workspace: &Workspace,
    now: FileNow<SettledFile>,
    request: &InsertNodeRequest,
) -> Result<(SettledFile, Inserted), Refusal> {
    let insertion = insertion_asked_for(workspace, &now.file, request)?;
    let facts = workspace.parser.line_facts(&request.file);
    let edit = insertion.edit().planned_in(&now.file, &facts);
    let after = file_after(workspace, &request.file, now, edit, request.author)?;
    let new_nodes = insertion.new_nodes(&after.file);
    let inserted = Inserted {
        lines: insertion.lines(),
        nodes: new_nodes
            .into_iter()
            .map(|position| after.file.node_line(position))
            .collect(),
        text: insertion.block,
        events: after.events,
    };
    Ok((after.file, inserted))
}

/// Where the text goes and what goes in with it, or why nothing can. The place is judged before
/// the text.
fn insertion_asked_for(
    workspace: &Workspace,
    file: &SettledFile,
    request: &InsertNodeRequest,
) -> Result<Insertion, Refusal> {
    let node = request.beside.node();
    let named = file.followed_for_certain(node)?;
    let facts = workspace.parser.line_facts(&request.file);
    let position = node_led_by(file, node_stood_for(file, named), &facts);
    let unit = unit_of(file, position, &facts)?;
    let text = request.text.trim_ascii();
    if text.is_empty() {
        return Err(Refusal::EmptyText);
    }
    // By the node named, not the one it stands for: an only item of a list is all of the list, and
    // an item put beside it must join that list.
    let least_gap = least_gap(file, named, &request.beside, &facts);
    Ok(match request.beside {
        Beside::Before(_) => Insertion::before(file, &unit, text, least_gap),
        Beside::After(_) => Insertion::after(file, &unit, text, least_gap),
    })
}
