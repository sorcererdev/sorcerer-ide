//! The `answer` command of the protocol feature: turns one request into one reply.

use crate::agents::SessionNow;
use crate::agents::queries::sessions::sessions;
use crate::documents::commands::add_block::{AddBlockRequest, add_block};
use crate::documents::commands::delete_definition::{DeleteDefinitionRequest, delete_definition};
use crate::documents::commands::open_document::open_document;
use crate::documents::commands::redo::redo;
use crate::documents::commands::remove_block::remove_block;
use crate::documents::commands::save_document::{SavedFile, save_document};
use crate::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use crate::documents::commands::undo::undo;
use crate::documents::queries::definition_in_block::{
    DefinitionInBlockRequest, DefinitionInFile, definition_in_block,
};
use crate::documents::queries::document_text::document_text;
use crate::documents::queries::nodes_to_add::{NodeToAdd, nodes_to_add};
use crate::documents::{
    BlockChange, BlockEdit, BlockNow, BlockNumber, BlockState, BlockTextEdit, DocumentName,
    DocumentNow, DocumentsRefusal, FindingNumber, GroupNumber, InGroup, Place,
};
use crate::kernel::hex_start::{HexStart, HexStartError};
use crate::kernel::node_id::NodeId;
use crate::protocol::commands::pass_told_on::pass_told_on;
use crate::protocol::main::Protocol;
use crate::protocol::messages::{
    Answer, Reply, Request, WireBeside, WireBlock, WireBlockChange, WireBlockEdit, WireDefinition,
    WireDocument, WireEdit, WireEvent, WireMade, WireNode, WireNodeLine, WireNodeNow,
    WireNodeToAdd, WirePlace, WireRefusal, WireSavedFile, WireSession, WireUnsaved,
};
use crate::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use crate::workspace::commands::create_file::{CreateFileRequest, create_file};
use crate::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use crate::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use crate::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use crate::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use crate::workspace::commands::look_again::look_again;
use crate::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use crate::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::main::Workspace;
use crate::workspace::queries::files::files;
use crate::workspace::queries::nodes::{NodesRequest, nodes};
use crate::workspace::queries::read_node::{ReadNodeRequest, read_node};
use crate::workspace::queries::unsaved_files::unsaved_files;
use crate::workspace::{
    Author, Beside, ChangeNumber, Event, FilePath, HeldNode, LastChange, NodeLine, NodeNow, Refusal,
};

/// The `answer` command: each request is one call to the workspace, made as `Author::Person`, or
/// for `Sessions` one call to `agents`, and its outcome or refusal is the reply. `protocol`
/// decides nothing beyond that.
///
/// A path or a node that the workspace's own types refuse to hold never reaches it: the path's
/// refusal is the workspace's (`path_outside_the_root`), and digits that are not a start of
/// 8 to 32 hex digits are `bad_node`, the one refusal `protocol` writes itself.
///
/// With `Nodes` of the example file, the reply is `Ok(Nodes(..))` with 116 lines; with
/// `ReadNode` of `106@5613ed51.76887934` it is `Ok(NodeText(..))` holding the text of `now`; with
/// `Sessions` and one session named `claude-code` `2.1.337` and connected 185 seconds, it is
/// `Ok(Sessions(..))` with that one session.
pub fn answer(protocol: &Protocol, request: Request) -> Reply {
    match call_a_feature(protocol, request) {
        Ok(answer) => Reply::Ok(answer),
        Err(refusal) => Reply::Refused(*refusal),
    }
}

/// A refusal on its way out, boxed so that every `Result` of this file stays small.
type Refused = Box<WireRefusal>;

fn call_a_feature(protocol: &Protocol, request: Request) -> Result<Answer, Refused> {
    let workspace = &*protocol.workspace;
    match request {
        Request::Nodes { file, kind, lines } => {
            let request = NodesRequest {
                file: path(&file)?,
                kind,
                lines,
            };
            let found = nodes(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Nodes(
                found.lines.into_iter().map(wire_node_line).collect(),
            ))
        }
        Request::ReadNode { file, node } => {
            let request = ReadNodeRequest {
                file: path(&file)?,
                node: held_node(&node)?,
            };
            let now = read_node(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::NodeText(wire_node_now(now)))
        }
        Request::UnsavedFiles => {
            let files = unsaved_files(workspace).map_err(wire_refusal)?;
            Ok(Answer::Unsaved(
                files.into_iter().map(wire_unsaved).collect(),
            ))
        }
        Request::ReplaceNode { file, node, text } => {
            let request = ReplaceNodeRequest {
                file: path(&file)?,
                node: held_node(&node)?,
                text,
                author: Author::Person,
            };
            let replaced = replace_node(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Replaced {
                node: replaced.node.map(wire_node_now),
                events: wire_events(replaced.events),
            })
        }
        Request::InsertNode { file, beside, text } => {
            let request = InsertNodeRequest {
                file: path(&file)?,
                beside: held_beside(&beside)?,
                text,
                author: Author::Person,
            };
            let inserted = insert_node(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Inserted {
                lines: inserted.lines,
                text: inserted.text,
                nodes: inserted.nodes.into_iter().map(wire_node_line).collect(),
                events: wire_events(inserted.events),
            })
        }
        Request::DeleteNode { file, node } => {
            let request = DeleteNodeRequest {
                file: path(&file)?,
                node: held_node(&node)?,
                author: Author::Person,
            };
            let deleted = delete_node(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Deleted {
                lines: deleted.lines,
                text: deleted.text,
                events: wire_events(deleted.events),
            })
        }
        Request::CreateFile { file, text } => {
            let request = CreateFileRequest {
                file: path(&file)?,
                text,
                author: Author::Person,
            };
            let created = create_file(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Created {
                file: wire_node_line(created.file),
                events: wire_events(created.events),
            })
        }
        Request::DeleteFile { file, node } => {
            let request = DeleteFileRequest {
                file: path(&file)?,
                node: held_node(&node)?,
                author: Author::Person,
            };
            let events = delete_file(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::FileDeleted {
                events: wire_events(events),
            })
        }
        Request::RenameFile { file, to } => {
            let request = RenameFileRequest {
                file: path(&file)?,
                to: path(&to)?,
                author: Author::Person,
            };
            let events = rename_file(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Renamed {
                events: wire_events(events),
            })
        }
        Request::SaveFile { file } => {
            let file = file.map(|file| path(&file)).transpose()?;
            let request = SaveFileRequest {
                file,
                author: Author::Person,
            };
            let events = save_file(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Saved {
                events: wire_events(events),
            })
        }
        Request::DiscardEdits { file } => {
            let request = DiscardEditsRequest {
                file: path(&file)?,
                author: Author::Person,
            };
            let events = discard_edits(workspace, &request).map_err(wire_refusal)?;
            Ok(Answer::Discarded {
                events: wire_events(events),
            })
        }
        Request::Sessions => Ok(Answer::Sessions(
            sessions(&protocol.agents)
                .into_iter()
                .map(wire_session)
                .collect(),
        )),
        Request::Watch { document } => watch(protocol, &document),
        Request::DocumentText { document } => document_of(protocol, &document),
        Request::AddBlock {
            document,
            file,
            node,
            place,
        } => add_a_block(protocol, &document, &file, &node, place),
        Request::RemoveBlock { document, block } => remove_a_block(protocol, &document, block),
        Request::Files => files_to_pick_from(workspace),
        Request::NodesToAdd { document, file } => {
            nodes_of_a_file_to_add(protocol, &document, &file)
        }
        Request::TypeInBlocks {
            document,
            edits,
            group,
        } => type_in(protocol, &document, &edits, group),
        Request::DefinitionAt {
            document,
            block,
            version,
            last_change,
            finding,
            byte,
        } => {
            let request = DefinitionInBlockRequest {
                document: document_name(&document)?,
                block: BlockNumber(block),
                version: hex_start(&version)?,
                last_change: LastChange::of_number_or_zero(last_change),
                finding: FindingNumber(finding),
                byte,
            };
            definition_around(protocol, &request)
        }
        Request::DeleteDefinition {
            document,
            file,
            node,
            lines_hash,
        } => {
            let request = DeleteDefinitionRequest {
                document: document_name(&document)?,
                file: path(&file)?,
                node: held_node(&node)?,
                lines_hash: hex_start(&lines_hash)?,
                author: Author::Person,
            };
            delete_a_definition(protocol, &request)
        }
        Request::Undo { document } => undo_in(protocol, &document),
        Request::Redo { document } => redo_in(protocol, &document),
        Request::SaveDocument { document } => save_a_document(protocol, &document),
        Request::LookAtTheDisk => {
            look_again(workspace).map_err(wire_refusal)?;
            Ok(Answer::Looking)
        }
        Request::Stop { discard } => {
            let unsaved = if discard {
                Unsaved::Discard
            } else {
                Unsaved::Refuse
            };
            close_workspace(workspace, &CloseWorkspaceRequest { unsaved }).map_err(wire_refusal)?;
            Ok(Answer::Stopped)
        }
    }
}

/// `Watch`: the document opened, made empty when it was not there.
fn watch(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let now = open_document(&protocol.documents, &name).map_err(documents_refusal)?;
    Ok(Answer::Document(wire_document(now)))
}

/// `DocumentText`: the document as it is now.
fn document_of(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let now = document_text(&protocol.documents, &name).map_err(documents_refusal)?;
    Ok(Answer::Document(wire_document(now)))
}

/// `AddBlock`: the node's whole lines added to the document, and the new block as it is now. Every
/// connection that watches the document is told of it, the one that asked too: the link holds its pushes
/// back until it has the reply.
fn add_a_block(
    protocol: &Protocol,
    document: &str,
    file: &str,
    node: &WireNode,
    place: WirePlace,
) -> Result<Answer, Refused> {
    let request = AddBlockRequest {
        document: document_name(document)?,
        file: path(file)?,
        node: held_node(node)?,
        place: match place {
            WirePlace::Top => Place::Top,
            WirePlace::Bottom => Place::Bottom,
        },
    };
    let block = add_block(&protocol.documents, &request).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockAdded {
        block: wire_block(block),
    })
}

/// `TypeInBlocks`: the edits made as the person's, all or none, and the changes that brings.
fn type_in(
    protocol: &Protocol,
    document: &str,
    edits: &[WireBlockEdit],
    group: Option<u64>,
) -> Result<Answer, Refused> {
    let request = TypeInBlocksRequest {
        document: document_name(document)?,
        edits: edits
            .iter()
            .map(block_text_edit)
            .collect::<Result<_, _>>()?,
        group: group.map_or(InGroup::New, |number| {
            InGroup::Numbered(GroupNumber(number))
        }),
        author: Author::Person,
    };
    let typed = type_in_blocks(&protocol.documents, &request).map_err(documents_refusal)?;
    Ok(Answer::Typed {
        group: typed.group.0,
        made: typed.made.into_iter().map(wire_made).collect(),
        changes: wire_block_changes(typed.changes),
    })
}

fn block_text_edit(edit: &WireBlockEdit) -> Result<BlockTextEdit, Refused> {
    Ok(BlockTextEdit {
        block: BlockNumber(edit.block),
        version: hex_start(&edit.version)?,
        last_change: LastChange::of_number_or_zero(edit.last_change),
        finding: FindingNumber(edit.finding),
        range: edit.range.0..edit.range.1,
        text: edit.text.clone(),
    })
}

fn wire_made((block, number): (BlockNumber, ChangeNumber)) -> WireMade {
    WireMade {
        block: block.0,
        number: number.get(),
    }
}

/// `Undo`: the document's newest group taken back.
fn undo_in(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let undone = undo(&protocol.documents, &name, Author::Person).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::Undone {
        group: undone.group.0,
        changes: wire_block_changes(undone.changes),
        shown: wire_numbers(&undone.shown),
        stayed_away: wire_numbers(&undone.stayed_away),
    })
}

/// `Redo`: the group undone last made again.
fn redo_in(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let redone = redo(&protocol.documents, &name, Author::Person).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::Redone {
        group: redone.group.0,
        changes: wire_block_changes(redone.changes),
        shown: wire_numbers(&redone.shown),
        stayed_away: wire_numbers(&redone.stayed_away),
    })
}

fn wire_numbers(blocks: &[BlockNumber]) -> Vec<u64> {
    blocks.iter().map(|block| block.0).collect()
}

/// `SaveDocument`: each of its files with unsaved edits saved, or refused on its own.
fn save_a_document(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let files =
        save_document(&protocol.documents, &name, Author::Person).map_err(documents_refusal)?;
    Ok(Answer::DocumentSaved {
        files: files.into_iter().map(wire_saved_file).collect(),
    })
}

/// `RemoveBlock`: the block taken out of the document. Every connection that watches the document is told
/// of it, the one that asked too, after it has the reply.
fn remove_a_block(protocol: &Protocol, document: &str, block: u64) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    remove_block(&protocol.documents, &name, BlockNumber(block)).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockRemoved {
        document: name.to_string(),
        block,
    })
}

/// `DefinitionAt`: the definition around a byte of a block, or none.
fn definition_around(
    protocol: &Protocol,
    request: &DefinitionInBlockRequest,
) -> Result<Answer, Refused> {
    let found = definition_in_block(&protocol.documents, request).map_err(documents_refusal)?;
    Ok(Answer::Definition {
        found: found.map(wire_definition),
    })
}

fn wire_definition(found: DefinitionInFile) -> WireDefinition {
    let definition = found.definition;
    WireDefinition {
        file: found.file.to_string(),
        node: wire_node(definition.node),
        name: definition.name,
        word: definition.word,
        lines: definition.lines,
        lines_hash: definition.lines_hash.map(|hash| hash.to_string()),
    }
}

/// `DeleteDefinition`: the definition deleted as the person's, and the changes that brings. Those who watch the
/// document are told which blocks went, after the reply.
fn delete_a_definition(
    protocol: &Protocol,
    request: &DeleteDefinitionRequest,
) -> Result<Answer, Refused> {
    let deleted = delete_definition(&protocol.documents, request).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::DefinitionDeleted {
        group: deleted.group.0,
        changes: wire_block_changes(deleted.changes),
        lines: deleted.lines,
    })
}

/// `Files`: the files of the repository.
fn files_to_pick_from(workspace: &Workspace) -> Result<Answer, Refused> {
    let found = files(workspace).map_err(wire_refusal)?;
    let paths = found.iter().map(|file| file.as_str().to_string());
    Ok(Answer::Files(paths.collect()))
}

/// `NodesToAdd`: the nodes of the file that may be added to the document.
fn nodes_of_a_file_to_add(
    protocol: &Protocol,
    document: &str,
    file: &str,
) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let file = path(file)?;
    let found = nodes_to_add(&protocol.documents, &name, &file).map_err(documents_refusal)?;
    Ok(Answer::NodesToAdd(
        found.into_iter().map(wire_node_to_add).collect(),
    ))
}

fn wire_node_to_add(found: NodeToAdd) -> WireNodeToAdd {
    let line = wire_node_line(found.node);
    WireNodeToAdd {
        node: line.node,
        kind: line.kind,
        lines: line.lines,
        first_line: line.first_line,
        in_block: found.in_block.map(|block| block.0),
    }
}

fn wire_saved_file(saved: SavedFile) -> WireSavedFile {
    let (version, refusal) = match saved.outcome {
        Ok(version) => (Some(version.to_string()), None),
        Err(refusal) => (None, Some(*wire_refusal(refusal))),
    };
    WireSavedFile {
        file: saved.file.as_str().to_string(),
        version,
        refusal,
    }
}

fn document_name(name: &str) -> Result<DocumentName, Refused> {
    DocumentName::new(name).map_err(documents_refusal)
}

/// A refusal of the documents feature, as the reply carries it: its own reason, or for a refusal
/// of the workspace that one's reason.
fn documents_refusal(refusal: DocumentsRefusal) -> Refused {
    match refusal {
        DocumentsRefusal::Workspace(refusal) => wire_refusal(refusal),
        other => Box::new(WireRefusal {
            reason: documents_reason_of(&other).to_string(),
            text: other.text(),
            now: None,
            files: Vec::new(),
        }),
    }
}

fn documents_reason_of(refusal: &DocumentsRefusal) -> &'static str {
    match refusal {
        DocumentsRefusal::BadName { .. } => "bad_document_name",
        DocumentsRefusal::NoSuchDocument { .. } => "no_such_document",
        DocumentsRefusal::BlockOverlaps { .. } => "block_overlaps",
        DocumentsRefusal::NoSuchBlock { .. } => "no_such_block",
        DocumentsRefusal::BlockNotShown { .. } => "block_not_shown",
        DocumentsRefusal::OutsideTheBlock { .. } => "outside_the_block",
        DocumentsRefusal::NotReadYet { .. } => "not_read_yet",
        DocumentsRefusal::DefinitionChanged => "node_changed",
        DocumentsRefusal::GroupClosed { .. } => "group_closed",
        DocumentsRefusal::NothingToUndo => "nothing_to_undo",
        DocumentsRefusal::NothingToRedo => "nothing_to_redo",
        DocumentsRefusal::Workspace(refusal) => reason_of(refusal),
    }
}

fn wire_document(now: DocumentNow) -> WireDocument {
    WireDocument {
        name: now.name.to_string(),
        list: now.list.0,
        blocks: now.blocks.into_iter().map(wire_block).collect(),
    }
}

/// A block's change as a reply and a push both carry it: with every digit of its versions, and its
/// author in words.
pub(super) fn wire_block_change(change: BlockChange) -> WireBlockChange {
    WireBlockChange {
        block: change.block.0,
        number: change.number.get(),
        old: change.old.to_string(),
        new: change.new.to_string(),
        finding: change.finding.0,
        author: change.author.to_string(),
        edits: change.edits.into_iter().map(wire_edit).collect(),
        lines: change.lines,
    }
}

fn wire_block_changes(changes: Vec<BlockChange>) -> Vec<WireBlockChange> {
    changes.into_iter().map(wire_block_change).collect()
}

fn wire_edit(edit: BlockEdit) -> WireEdit {
    WireEdit {
        range: (edit.range.start, edit.range.end),
        text: edit.text,
    }
}

/// A block as a reply and a push both carry it.
pub(super) fn wire_block(block: BlockNow) -> WireBlock {
    let (state, reason) = wire_state(&block.state);
    WireBlock {
        number: block.number.0,
        file: block.file.as_str().to_string(),
        kind: block.kind,
        first_line: block.first_line,
        state: state.to_string(),
        reason,
        lines: block.lines,
        text: block.text,
        version: block.version.to_string(),
        last_change: block.last_change.number_or_zero(),
        finding: block.finding.0,
        unsaved: block.unsaved,
    }
}

/// The state's name on the wire, and for an unreadable block the refusal's text.
fn wire_state(state: &BlockState) -> (&'static str, Option<String>) {
    match state {
        BlockState::Shown => ("shown", None),
        BlockState::Unreadable { reason } => ("unreadable", Some(reason.text())),
        BlockState::Lost => ("lost", None),
    }
}

fn path(file: &str) -> Result<FilePath, Refused> {
    FilePath::new(file).map_err(wire_refusal)
}

fn held_node(node: &WireNode) -> Result<HeldNode, Refused> {
    Ok(HeldNode {
        position: node.position,
        version: hex_start(&node.version)?,
        hash: hex_start(&node.hash)?,
    })
}

fn held_beside(beside: &WireBeside) -> Result<Beside, Refused> {
    Ok(match beside {
        WireBeside::Before(node) => Beside::Before(held_node(node)?),
        WireBeside::After(node) => Beside::After(held_node(node)?),
    })
}

fn hex_start(digits: &str) -> Result<HexStart, Refused> {
    HexStart::parse(digits).map_err(|error| bad_node(digits, &error))
}

fn bad_node(digits: &str, error: &HexStartError) -> Refused {
    let problem = match error {
        HexStartError::TooShort { digits } => {
            format!("it has {digits} digits and needs at least 8")
        }
        HexStartError::TooLong { digits } => format!("it has {digits} digits and at most 32 fit"),
        HexStartError::NotHex { at } => format!("the character at place {at} is not a hex digit"),
    };
    Box::new(WireRefusal {
        reason: "bad_node".to_string(),
        text: format!("`{digits}` is not the start of a version or hash: {problem}."),
        now: None,
        files: Vec::new(),
    })
}

fn wire_refusal(refusal: Refusal) -> Refused {
    Box::new(WireRefusal {
        reason: reason_of(&refusal).to_string(),
        text: refusal.text(),
        now: match &refusal {
            Refusal::NodeChanged { now } => Some(wire_node_now(now.clone())),
            _ => None,
        },
        files: match &refusal {
            Refusal::Unsaved { files } | Refusal::SavedInPart { saved: files, .. } => {
                files.iter().map(|file| file.as_str().to_string()).collect()
            }
            _ => Vec::new(),
        },
    })
}

fn reason_of(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::PathOutsideTheRoot { .. } => "path_outside_the_root",
        Refusal::PathIntoGit { .. } => "path_into_git",
        Refusal::AnotherSpelling { .. } => "another_spelling",
        Refusal::NoSuchFile { .. } => "no_such_file",
        Refusal::AlreadyThere { .. } => "already_there",
        Refusal::NotUtf8 { .. } => "not_utf8",
        Refusal::NodeGone => "node_gone",
        Refusal::NodeChanged { .. } => "node_changed",
        Refusal::ReadAgain(_) => "read_again",
        Refusal::TwoVersionsFit { .. } => "two_versions_fit",
        Refusal::NoSuchNode => "no_such_node",
        Refusal::SharesALine { .. } => "shares_a_line",
        Refusal::NothingBesideTheRoot => "nothing_beside_the_root",
        Refusal::NodeInsideTheFile { .. } => "node_inside_the_file",
        Refusal::BreaksTheParse => "breaks_the_parse",
        Refusal::ChangesANodeBeside { .. } => "changes_a_node_beside",
        Refusal::LandsElsewhere { .. } => "lands_elsewhere",
        Refusal::EmptyText => "empty_text",
        Refusal::ChangedOnDisk { .. } => "changed_on_disk",
        Refusal::Unsaved { .. } => "unsaved",
        Refusal::Disk { .. } => "disk",
        Refusal::FilesNotListed { .. } => "files_not_listed",
        Refusal::TextChanged { .. } => "text_changed",
        Refusal::NoSuchRange { .. } => "no_such_range",
        Refusal::EditsOverlap { .. } => "edits_overlap",
        Refusal::ChangedSince { .. } => "changed_since",
        Refusal::EditNotKept { .. } => "edit_not_kept",
        Refusal::NotParsing { .. } => "not_parsing",
        Refusal::Closed => "closed",
        Refusal::SavedInPart { .. } => "saved_in_part",
    }
}

fn wire_node(id: NodeId) -> WireNode {
    WireNode {
        position: id.position,
        version: id.version.to_string(),
        hash: id.hash.to_string(),
    }
}

fn wire_node_now(now: NodeNow) -> WireNodeNow {
    WireNodeNow {
        node: wire_node(now.id),
        text: now.text,
        lines: now.lines,
    }
}

fn wire_node_line(line: NodeLine) -> WireNodeLine {
    WireNodeLine {
        node: wire_node(line.id),
        kind: line.kind,
        lines: line.lines,
        first_line: line.first_line,
    }
}

fn wire_unsaved(file: crate::workspace::queries::unsaved_files::UnsavedFile) -> WireUnsaved {
    WireUnsaved {
        file: file.file.as_str().to_string(),
        disk_moved: file.disk_moved,
    }
}

fn wire_session(session: SessionNow) -> WireSession {
    WireSession {
        number: session.number.get(),
        client: session.client.and_then(|client| client.in_one_line()),
        connected_seconds: session.connected_for.as_secs(),
    }
}

fn wire_events(events: Vec<Event>) -> Vec<WireEvent> {
    events.into_iter().map(wire_event).collect()
}

fn wire_event(event: Event) -> WireEvent {
    match event {
        Event::FileChanged {
            file,
            old,
            new,
            author,
            ..
        } => WireEvent {
            what: "file_changed".to_string(),
            file: file.as_str().to_string(),
            old: Some(old.to_string()),
            new: Some(new.to_string()),
            to: None,
            author: Some(author.to_string()),
        },
        Event::FileSaved {
            file,
            version,
            author,
        } => WireEvent {
            what: "file_saved".to_string(),
            file: file.as_str().to_string(),
            old: None,
            new: Some(version.to_string()),
            to: None,
            author: Some(author.to_string()),
        },
        Event::FileCreated {
            file,
            version,
            author,
            ..
        } => WireEvent {
            what: "file_created".to_string(),
            file: file.as_str().to_string(),
            old: None,
            new: Some(version.to_string()),
            to: None,
            author: Some(author.to_string()),
        },
        Event::FileDeleted {
            file,
            version,
            author,
            ..
        } => WireEvent {
            what: "file_deleted".to_string(),
            file: file.as_str().to_string(),
            old: Some(version.to_string()),
            new: None,
            to: None,
            author: Some(author.to_string()),
        },
        Event::FileUnreadable {
            file,
            version,
            author,
        } => WireEvent {
            what: "file_unreadable".to_string(),
            file: file.as_str().to_string(),
            old: Some(version.to_string()),
            new: None,
            to: None,
            author: Some(author.to_string()),
        },
        Event::FileRenamed { from, to, author } => WireEvent {
            what: "file_renamed".to_string(),
            file: from.as_str().to_string(),
            old: None,
            new: None,
            to: Some(to.as_str().to_string()),
            author: Some(author.to_string()),
        },
        // No reply carries this one: a command that is done announces its change instead.
        Event::FileSettled { file, version } => WireEvent {
            what: "file_settled".to_string(),
            file: file.as_str().to_string(),
            old: None,
            new: Some(version.to_string()),
            to: None,
            author: None,
        },
    }
}
