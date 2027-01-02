//! A reply, or a failure to get one, as the text the command line prints.

use crate::cli::queries::history_text::{history_text, version_lines_text};
use crate::protocol::messages::{
    Answer, LinkError, Reply, WireAgent, WireBlock, WireDefinition, WireDocument, WireEvent,
    WireFileInside, WireFolder, WireFound, WireNode, WireNodeLine, WireNodeNow, WireNodeToAdd,
    WireRefusal, WireReviewGroup, WireReviewRow, WireRowIs, WireSavedFile, WireSession,
    WireUnsaved,
};
use crate::tool_server::ToolsLinkError;

/// What to print, and whether the command went well (a refusal is not success).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyText {
    pub text: String,
    pub success: bool,
}

/// Says a reply in plain words. A refusal prints the workspace's own text, and for a changed node
/// the node as it is now below it.
///
/// ```
/// use sorcerer_ide::cli::queries::reply_text::reply_text;
/// use sorcerer_ide::protocol::messages::{Answer, Reply};
/// let shown = reply_text(&Reply::Ok(Answer::Stopped));
/// assert_eq!(shown.text, "stopped");
/// assert!(shown.success);
/// ```
pub fn reply_text(reply: &Reply) -> ReplyText {
    match reply {
        Reply::Ok(answer) => ReplyText {
            text: answer_text(answer),
            success: true,
        },
        Reply::Refused(refusal) => ReplyText {
            text: refusal_text(refusal),
            success: false,
        },
    }
}

/// Why no reply came, with what to do about it where there is something to do.
///
/// ```
/// use sorcerer_ide::cli::queries::reply_text::link_error_text;
/// use sorcerer_ide::protocol::messages::LinkError;
/// assert_eq!(
///     link_error_text(&LinkError::AlreadyServing),
///     "a core is already serving this repository"
/// );
/// ```
pub fn link_error_text(error: &LinkError) -> String {
    match error {
        LinkError::NoCore => {
            "no core is running for this repository; start one with `sorcerer-ide serve`"
                .to_string()
        }
        LinkError::AlreadyServing => "a core is already serving this repository".to_string(),
        LinkError::NoAnswer => no_answer_text(),
        LinkError::NotOnThisSystem => "serving is built for Unix only".to_string(),
        LinkError::Broken(message) => format!("the link to the core failed: {message}"),
    }
}

/// The core goes on with a request that nobody waits for any more, so an edit asked for twice could be made twice.
fn no_answer_text() -> String {
    "the core did not answer within 30 seconds, and may still do what you asked. Before you ask again, look with \
     `sorcerer-ide status`, or read the node."
        .to_string()
}

/// Why an agent could not be connected to the core, or the core could not listen for agents, with
/// what to do about it where there is something to do.
///
/// ```
/// use sorcerer_ide::cli::queries::reply_text::bridge_error_text;
/// use sorcerer_ide::tool_server::ToolsLinkError;
/// assert_eq!(
///     bridge_error_text(&ToolsLinkError::NoCore),
///     "no core is serving this repository; start one with `sorcerer-ide serve`"
/// );
/// ```
pub fn bridge_error_text(error: &ToolsLinkError) -> String {
    match error {
        ToolsLinkError::NoCore => {
            "no core is serving this repository; start one with `sorcerer-ide serve`".to_string()
        }
        ToolsLinkError::AlreadyServing => "a core is already serving this repository".to_string(),
        ToolsLinkError::NotOnThisSystem => "serving is built for Unix only".to_string(),
        ToolsLinkError::Broken(message) => format!("the link to the core failed: {message}"),
    }
}

/// What the bridge says when the core ended the session. It does not say that the core stopped: a
/// line over 16 MiB, or a fault in the core while it answers, ends one session and the core goes
/// on.
///
/// ```
/// use sorcerer_ide::cli::queries::reply_text::core_closed_text;
/// assert_eq!(core_closed_text(), "the core closed the connection");
/// ```
pub fn core_closed_text() -> &'static str {
    "the core closed the connection"
}

fn answer_text(answer: &Answer) -> String {
    match answer {
        Answer::Nodes(lines) => nodes_text(lines),
        Answer::NodeText(now) => now.text.clone(),
        Answer::Unsaved(files) => unsaved_text(files),
        Answer::Replaced { node, .. } => replaced_text(node.as_ref()),
        Answer::Inserted {
            lines, text, nodes, ..
        } => inserted_text(*lines, text, nodes),
        Answer::Created { file, events } => created_text(file, events),
        Answer::Deleted { lines, text, .. } => deleted_text(*lines, text),
        Answer::FileDeleted { events } => file_deleted_text(events),
        Answer::Renamed { events } => renamed_text(events),
        Answer::Saved { events } => saved_text(events),
        Answer::Discarded { events } => discarded_text(events),
        Answer::Sessions(sessions) => sessions_text(sessions),
        Answer::Document(document) => document_reply_text(document),
        Answer::BlockAdded {
            block, was_there, ..
        } => block_added_text(block, *was_there),
        Answer::BlockRemoved { document, block } => block_removed_text(document, *block),
        Answer::AllBlocksRemoved { document } => format!("removed every block of {document}"),
        Answer::BlockMoved { document, block } => format!("moved block {block} of {document}"),
        Answer::BlockClosed {
            document,
            block,
            closed,
        } => block_closed_text(document, *block, *closed),
        Answer::CursorNoted => "noted where the cursor is".to_string(),
        Answer::BlockShrunk { document, shown } => block_shrunk_text(document, shown),
        Answer::Files(files) => files.join("\n"),
        Answer::NodesToAdd(nodes) => nodes_to_add_text(nodes),
        Answer::Found { rows, .. } => found_text(rows),
        Answer::Inside { folders, files } => inside_text(folders, files),
        Answer::Typed { group, .. } => format!("typed, in group {group}"),
        Answer::Undone { group, .. } => format!("undone: group {group}"),
        Answer::Redone { group, .. } => format!("redone: group {group}"),
        Answer::Definition { found } => definition_text(found.as_ref()),
        Answer::DefinitionDeleted { group, lines, .. } => {
            format!("deleted {}, in group {group}", lines_text(*lines))
        }
        Answer::DocumentSaved { files } => document_saved_text(files),
        Answer::ToReview { groups } => to_review_text(groups),
        Answer::History(history) => history_text(history),
        Answer::VersionLines { lines, more } => version_lines_text(lines, *more),
        Answer::Accepted { done, .. } => format!("accepted {}", rows_text(done.len())),
        Answer::Rejected { done, .. } => format!("rejected {}", rows_text(done.len())),
        Answer::BroughtBack { file, line, .. } => format!("brought back at {file}:{line}"),
        Answer::TaskGiven { task } => format!("task {}: {}", task.number, task.title),
        Answer::TaskStopping => "the task is stopping".to_string(),
        Answer::TaskForgotten => "the task is forgotten".to_string(),
        Answer::NoteBlocksOpen => "the notes are open".to_string(),
        Answer::OfferedShown { first, gone } => {
            offered_shown_text(first.as_ref().map(|first| first.block), *gone)
        }
        Answer::Looking => "looking".to_string(),
        Answer::Stopped => "stopped".to_string(),
    }
}

/// One line per node: the position right-aligned to the widest, the id, the kind, the lines and
/// the first line of the node, two spaces between the columns.
fn nodes_text(lines: &[WireNodeLine]) -> String {
    let width = lines
        .iter()
        .map(|line| line.node.position.to_string().len())
        .max()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| node_line_text(line, width))
        .collect::<Vec<_>>()
        .join("\n")
}

fn node_line_text(line: &WireNodeLine, position_width: usize) -> String {
    let position = format!("{:>position_width$}", line.node.position);
    format!(
        "{position}@{}  {}  lines {}-{}  {}",
        short_digits(&line.node),
        line.kind,
        line.lines.0,
        line.lines.1,
        line.first_line
    )
}

/// `5613ed51.76887934`: the first 8 digits of the version and of the hash.
fn short_digits(node: &WireNode) -> String {
    format!("{}.{}", first_8(&node.version), first_8(&node.hash))
}

fn first_8(digits: &str) -> &str {
    digits.get(..8).unwrap_or(digits)
}

fn short_id(node: &WireNode) -> String {
    format!("{}@{}", node.position, short_digits(node))
}

fn replaced_text(node: Option<&WireNodeNow>) -> String {
    match node {
        Some(now) => format!(
            "changed, not saved. The node is now {}",
            short_id(&now.node)
        ),
        None => {
            "changed, not saved. The node is gone: the new text is not one node of the same kind."
                .to_string()
        }
    }
}

/// The lines the text stands on, the new nodes when there are any, and the text as it landed.
///
/// ```text
/// inserted at lines 37-43, not saved. The new nodes:
/// 185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]
/// 188@6710f452.27c6dc82  function_item  lines 38-43  fn two_fixed_clocks_set_to_one_time_agree() {
/// as it landed:
/// #[test]
/// ...
/// ```
fn inserted_text(lines: (usize, usize), text: &str, nodes: &[WireNodeLine]) -> String {
    let first = format!("inserted at lines {}-{}, not saved.", lines.0, lines.1);
    let listed = if nodes.is_empty() {
        first
    } else {
        format!("{first} The new nodes:\n{}", nodes_text(nodes))
    };
    format!("{listed}\nas it landed:\n{text}")
}

/// `created src/new.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)`. The path is the
/// one of the `file_created` event.
fn created_text(file: &WireNodeLine, events: &[WireEvent]) -> String {
    let path = events
        .iter()
        .find(|event| event.what == "file_created")
        .map_or("the file", |event| event.file.as_str());
    let count = file.lines.1 + 1 - file.lines.0;
    let lines = if count == 1 {
        "1 line".to_string()
    } else {
        format!("{count} lines")
    };
    format!(
        "created {path}, not saved. The file is {} ({lines})",
        short_id(&file.node)
    )
}

/// The lines taken out and their text: `deleted line 9, not saved:` for one line,
/// `deleted lines 45-50, not saved:` for more, then the text.
fn deleted_text(lines: (usize, usize), text: &str) -> String {
    format!("deleted {}, not saved:\n{text}", lines_text(lines))
}

/// `line 35`, or `lines 35-37`.
fn lines_text((first, last): (usize, usize)) -> String {
    if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}-{last}")
    }
}

/// `fn now, lines 35-37 of src/clock.rs`.
fn definition_text(found: Option<&WireDefinition>) -> String {
    found.map_or("no definition".to_string(), |found| {
        let WireDefinition {
            word, name, file, ..
        } = found;
        format!("{word} {name}, {} of {file}", lines_text(found.lines))
    })
}

/// `deleted tests/system_clock.rs`. The path is the one of the `file_deleted` event: a change
/// taken in from the disk may come before it.
fn file_deleted_text(events: &[WireEvent]) -> String {
    let path = events
        .iter()
        .find(|event| event.what == "file_deleted")
        .map_or("the file", |event| event.file.as_str());
    format!("deleted {path}")
}

/// `renamed tests/clock.rs to tests/fixed_clock.rs`. Both paths are the ones of the
/// `file_renamed` event: a change taken in from the disk may come before it.
fn renamed_text(events: &[WireEvent]) -> String {
    let (from, to) = events
        .iter()
        .find(|event| event.what == "file_renamed")
        .map_or(("the file", "its new path"), |event| {
            (
                event.file.as_str(),
                event.to.as_deref().unwrap_or("its new path"),
            )
        });
    format!("renamed {from} to {to}")
}

fn saved_text(events: &[WireEvent]) -> String {
    let saved: Vec<String> = events
        .iter()
        .filter(|event| event.what == "file_saved")
        .map(|event| format!("saved {}", event.file))
        .collect();
    if saved.is_empty() {
        "nothing to save".to_string()
    } else {
        saved.join("\n")
    }
}

fn discarded_text(events: &[WireEvent]) -> String {
    if events.is_empty() {
        return "nothing to discard".to_string();
    }
    events
        .iter()
        .map(discarded_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// `discarded the edits to src/a.rs`, or for a new file, which the discard took away whole,
/// `discarded src/new.rs, which was never saved`.
fn discarded_line(event: &WireEvent) -> String {
    if event.what == "file_deleted" {
        format!("discarded {}, which was never saved", event.file)
    } else {
        format!("discarded the edits to {}", event.file)
    }
}

fn unsaved_text(files: &[WireUnsaved]) -> String {
    if files.is_empty() {
        return "nothing unsaved".to_string();
    }
    files
        .iter()
        .map(|unsaved| match unsaved.disk_moved {
            true => format!("{}  unsaved, and changed on disk", unsaved.file),
            false => format!("{}  unsaved", unsaved.file),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The document's heading, then each block: its line, and below it its text when it is shown.
///
/// ```text
/// document main, 1 block
/// -- 1  src/platform/adapters/fixed_clock.rs  lines 1-38  file
/// //! The fixed clock: ...
/// ```
fn document_reply_text(document: &WireDocument) -> String {
    std::iter::once(document_heading_text(document))
        .chain(document.blocks.iter().map(block_text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `document main, no blocks`, `document main, 1 block` or `document main, 3 blocks`.
fn document_heading_text(document: &WireDocument) -> String {
    let count = match document.blocks.len() {
        0 => "no blocks".to_string(),
        1 => "1 block".to_string(),
        many => format!("{many} blocks"),
    };
    format!("document {}, {count}", document.name)
}

/// The block's line, and for a shown block its text without its last line end, as the printing
/// adds one.
fn block_text(block: &WireBlock) -> String {
    let line = block_line_text(block);
    if block.state == "shown" {
        let text = block.text.strip_suffix('\n').unwrap_or(&block.text);
        format!("{line}\n{text}")
    } else {
        line
    }
}

/// `-- 1  src/a.rs  lines 1-38  file`, then `  unsaved` when the file has unsaved edits, and
/// `  lost` or `  unreadable: <reason>` when the block is not shown. At the end is who brought it and why.
fn block_line_text(block: &WireBlock) -> String {
    let unsaved = if block.unsaved { "  unsaved" } else { "" };
    format!(
        "-- {}  {}  lines {}-{}  {}{unsaved}{}{}",
        block.number,
        block.file,
        block.lines.0,
        block.lines.1,
        block.kind,
        block_state_text(block),
        block_brought_text(block)
    )
}

/// `  task 1  show the clock: reads the time`, or nothing for a block that a person added.
fn block_brought_text(block: &WireBlock) -> String {
    let brought = block.brought.as_ref();
    brought.map_or(String::new(), |it| format!("  {}: {}", it.by, it.why))
}

fn block_state_text(block: &WireBlock) -> String {
    match block.state.as_str() {
        "lost" => "  lost".to_string(),
        "unreadable" => format!(
            "  unreadable: {}",
            block.reason.as_deref().unwrap_or("it cannot be read")
        ),
        _ => String::new(),
    }
}

/// `added block 1: src/platform/adapters/fixed_clock.rs lines 1-38`, or `it is there already, in block 3`.
fn block_added_text(block: &WireBlock, was_there: bool) -> String {
    if was_there {
        return format!("it is there already, in block {}", block.number);
    }
    format!(
        "added block {}: {} lines {}-{}",
        block.number, block.file, block.lines.0, block.lines.1
    )
}

/// `shown from block 7; 2 of them are gone`.
fn offered_shown_text(first: Option<u64>, gone: usize) -> String {
    let Some(first) = first else {
        return "all of them are gone".to_string();
    };
    match gone {
        0 => format!("shown from block {first}"),
        1 => format!("shown from block {first}; 1 of them is gone"),
        gone => format!("shown from block {first}; {gone} of them are gone"),
    }
}

/// `removed block 2 of main`.
fn block_removed_text(document: &str, block: u64) -> String {
    format!("removed block {block} of {document}")
}

/// `closed block 2 of notes`, or `opened block 2 of notes`.
fn block_closed_text(document: &str, block: u64, closed: bool) -> String {
    let done = if closed { "closed" } else { "opened" };
    format!("{done} block {block} of {document}")
}

/// `shown again in main: block 1, block 2`.
fn block_shrunk_text(document: &str, shown: &[WireBlock]) -> String {
    let shown = shown.iter().map(|block| format!("block {}", block.number));
    let shown: Vec<String> = shown.collect();
    format!("shown again in {document}: {}", shown.join(", "))
}

/// One line per node, as `nodes_text` writes it, with `  in block 1` after one that a block is in the way
/// of.
fn nodes_to_add_text(nodes: &[WireNodeToAdd]) -> String {
    nodes
        .iter()
        .map(node_to_add_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn node_to_add_text(found: &WireNodeToAdd) -> String {
    let marked = found
        .in_block
        .map(|block| format!("  in block {block}"))
        .unwrap_or_default();
    format!(
        "{}  {}  lines {}-{}  {}{marked}",
        short_id(&found.node),
        found.kind,
        found.lines.0,
        found.lines.1,
        found.first_line
    )
}

/// One line per row: `FixedClock::now  fn  src/platform/adapters/fixed_clock.rs`, and the path alone for a file.
fn found_text(rows: &[WireFound]) -> String {
    let line = |row: &WireFound| match (&row.line, &row.node) {
        (Some(line), _) => format!("{}:{}  {}", row.file, line.number, line.piece),
        (None, Some(_)) => format!("{}  {}  {}", row.name, row.word, row.file),
        (None, None) => row.file.clone(),
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// One line for each thing inside: `src/kernel  folder`, `src/lib.rs  file` or `fn now, lines 35-37 of src/a.rs`. A path
/// that has nothing to give is a line too: `src/old: gone`, with the reason of one that is refused.
fn inside_text(folders: &[WireFolder], files: &[WireFileInside]) -> String {
    let folders = folders.iter().flat_map(lines_of_a_folder);
    let files = files.iter().flat_map(lines_of_a_file);
    folders.chain(files).collect::<Vec<_>>().join("\n")
}

fn lines_of_a_folder(folder: &WireFolder) -> Vec<String> {
    if folder.is != "there" {
        return vec![nothing_inside_text(
            &folder.path,
            &folder.is,
            folder.reason.as_deref(),
        )];
    }
    let entries = folder.entries.iter();
    entries
        .map(|entry| match folder.path.as_str() {
            "" => format!("{}  {}", entry.name, entry.is),
            path => format!("{path}/{}  {}", entry.name, entry.is),
        })
        .collect()
}

fn lines_of_a_file(inside: &WireFileInside) -> Vec<String> {
    let WireFileInside {
        file,
        is,
        definitions,
        reason,
    } = inside;
    if is != "listed" {
        return vec![nothing_inside_text(file, is, reason.as_deref())];
    }
    let definitions = definitions.iter();
    definitions
        .map(|found| {
            let lines = lines_text(found.lines);
            format!("{} {}, {lines} of {file}", found.word, found.name)
        })
        .collect()
}

fn nothing_inside_text(path: &str, is: &str, reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("{path}: {is}: {reason}"),
        None => format!("{path}: {is}"),
    }
}

/// One line a file: `saved src/a.rs`, or `src/a.rs: ` and why it was not saved.
fn document_saved_text(files: &[WireSavedFile]) -> String {
    if files.is_empty() {
        return "nothing to save".to_string();
    }
    files
        .iter()
        .map(|saved| match &saved.refusal {
            Some(refusal) => format!("{}: {}", saved.file, refusal_text(refusal)),
            None => format!("saved {}", saved.file),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Each group: the agents that made its changes, and below them a line for each row.
///
/// ```text
/// session 1 (claude-code 2.1.337)
///   src/platform/adapters/fixed_clock.rs  fn now, lines 35-38  +2 -1
///   src/new.rs  a new file  +16 -0
/// session 1 of an earlier run, session 2
///   Cargo.toml  the rest of the file, line 12  +1 -1
/// ```
fn to_review_text(groups: &[WireReviewGroup]) -> String {
    if groups.is_empty() {
        return "nothing to review".to_string();
    }
    groups
        .iter()
        .flat_map(|group| {
            let rows = group.rows.iter().map(review_row_text);
            std::iter::once(agents_text(&group.by)).chain(rows)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn agents_text(agents: &[WireAgent]) -> String {
    agents.iter().map(agent_text).collect::<Vec<_>>().join(", ")
}

/// `session 1 (claude-code 2.1.337)`, or `session 1 of an earlier run`, each with its client when that is known.
fn agent_text(agent: &WireAgent) -> String {
    let run = if agent.of_this_run {
        ""
    } else {
        " of an earlier run"
    };
    let client = agent.client.as_ref().map(|client| format!(" ({client})"));
    format!(
        "session {}{run}{}",
        agent.session,
        client.unwrap_or_default()
    )
}

/// The file, what the row is, and how many lines came and went.
fn review_row_text(row: &WireReviewRow) -> String {
    let what = match &row.what {
        WireRowIs::Definition { word, name } => format!("{word} {name}, {}", lines_text(row.lines)),
        WireRowIs::RestOfFile => format!("the rest of the file, {}", lines_text(row.lines)),
        WireRowIs::NewFile => "a new file".to_string(),
        WireRowIs::DeletedFile => "deleted".to_string(),
        WireRowIs::Renamed { from } => return format!("  {}  renamed from {from}", row.file),
    };
    let came: usize = row.hunks.iter().map(|hunk| hunk.new.len()).sum();
    let went: usize = row.hunks.iter().map(|hunk| hunk.old.len()).sum();
    format!("  {}  {what}  +{came} -{went}", row.file)
}

/// `1 row` or `3 rows`.
fn rows_text(count: usize) -> String {
    if count == 1 {
        "1 row".to_string()
    } else {
        format!("{count} rows")
    }
}

/// One line per session: its number, its client padded to the widest (`(not yet named)` when it
/// has none), and the whole minutes it has been connected, two spaces between the columns. With
/// none connected, a sentence says so.
///
/// 185 seconds is `connected for 3 min`; 20 seconds is `connected for 0 min`.
fn sessions_text(sessions: &[WireSession]) -> String {
    if sessions.is_empty() {
        return "no sessions are connected".to_string();
    }
    let clients: Vec<&str> = sessions.iter().map(client_text).collect();
    let width = clients
        .iter()
        .map(|client| client.chars().count())
        .max()
        .unwrap_or(0);
    sessions
        .iter()
        .zip(clients)
        .map(|(session, client)| session_line_text(session, client, width))
        .collect::<Vec<_>>()
        .join("\n")
}

fn client_text(session: &WireSession) -> &str {
    session.client.as_deref().unwrap_or("(not yet named)")
}

fn session_line_text(session: &WireSession, client: &str, client_width: usize) -> String {
    format!(
        "{}  {client:<client_width$}  connected for {} min",
        session.number,
        session.connected_seconds / 60
    )
}

fn refusal_text(refusal: &WireRefusal) -> String {
    match &refusal.now {
        Some(now) => format!("{}\n{}\n{}", refusal.text, short_id(&now.node), now.text),
        None => refusal.text.clone(),
    }
}
