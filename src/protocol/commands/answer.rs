//! The `answer` command of the protocol feature: turns one request into one reply.

use std::collections::BTreeSet;
use std::ops::Range;
use std::time::UNIX_EPOCH;

use crate::agents::queries::sessions::sessions;
use crate::agents::{NotStarted, SessionNow};
use crate::definitions::commands::ask_for_a_reading::ask_for_a_reading;
use crate::definitions::commands::read_the_repository::LONGEST_FILE_PARSED;
use crate::definitions::queries::definitions_as_read::definitions_as_read;
use crate::definitions::queries::find::{FindRequest, find};
use crate::definitions::{FoundLine, FoundRow, IgnoredFiles, Rest, What};
use crate::documents::commands::add_block::{AddBlockRequest, add_block};
use crate::documents::commands::close_block::{CloseBlockRequest, close_block};
use crate::documents::commands::delete_definition::{DeleteDefinitionRequest, delete_definition};
use crate::documents::commands::move_block::{MoveBlockRequest, move_block};
use crate::documents::commands::note_cursor::note_cursor;
use crate::documents::commands::open_document::open_document;
use crate::documents::commands::redo::redo;
use crate::documents::commands::remove_all_blocks::remove_all_blocks;
use crate::documents::commands::remove_block::remove_block;
use crate::documents::commands::save_document::{SavedFile, save_document};
use crate::documents::commands::shrink_block::shrink_block;
use crate::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use crate::documents::commands::undo::undo;
use crate::documents::queries::definition_in_block::{
    DefinitionInBlockRequest, DefinitionInFile, definition_in_block,
};
use crate::documents::queries::document_text::document_text;
use crate::documents::queries::nodes_to_add::{NodeToAdd, nodes_to_add};
use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::documents::{
    AskingState, BlockChange, BlockEdit, BlockNow, BlockNumber, BlockState, BlockTextEdit, Brought,
    ByteInFile, CursorOfAWindow, Direction, DocumentName, DocumentNow, DocumentsRefusal,
    FindingNumber, GroupNumber, InGroup, Place, Role, RoleKind, Shut, WindowNumber,
};
use crate::history::queries::place_now::HistoryPlace;
use crate::kernel::hash::Hash;
use crate::kernel::hex_start::{HexStart, HexStartError};
use crate::kernel::node_id::NodeId;
use crate::notes::commands::ask_from_code::ask_from_code;
use crate::notes::commands::give_block::give_block;
use crate::notes::commands::make_here::{MakeHereRequest, make_here};
use crate::notes::commands::open_blocks::open_blocks;
use crate::notes::commands::put_code::{PutCodeRequest, put_code};
use crate::notes::commands::save_notes::save_notes;
use crate::notes::commands::show_offered_here::show_offered_here;
use crate::notes::commands::write_answers::write_answers;
use crate::notes::{NotesRefusal, ToMake, notes_document};
use crate::protocol::commands::answer_history::{
    bring_a_version_back, in_seconds, lines_of_a_version, versions_of,
};
use crate::protocol::commands::pass_told_on::pass_told_on;
use crate::protocol::commands::push_tasks::{push_tasks, wire_task};
use crate::protocol::commands::tell_to_review::tell_to_review;
use crate::protocol::main::Protocol;
use crate::protocol::messages::{
    Answer, Reply, Request, WireAgent, WireAsked, WireBeside, WireBlock, WireBlockChange,
    WireBlockEdit, WireBrought, WireByteInFile, WireDefinition, WireDefinitionInside,
    WireDirection, WireDocument, WireEdit, WireEntry, WireEvent, WireFileInside, WireFolder,
    WireFound, WireFoundLine, WireHunk, WireMade, WireNode, WireNodeLine, WireNodeNow,
    WireNodeToAdd, WirePlace, WirePlaceAsked, WirePlaceShown, WireRefusal, WireReviewGroup,
    WireReviewRow, WireRole, WireRowIs, WireRowRefused, WireRowSeen, WireSavedFile, WireSent,
    WireSession, WireToMake, WireUnsaved, WireWhat,
};
use crate::review::commands::accept::accept;
use crate::review::commands::reject::{RejectRequest, RowRefused, reject};
use crate::review::queries::lines_to_review::lines_to_review;
use crate::review::queries::to_review::to_review;
use crate::review::{
    AgentNow, Hunk, HunkNumber, ReviewRefusal, Row, RowIs, RowSeen, Seen, ToReview,
};
use crate::tasks::commands::forget_task::forget_task;
use crate::tasks::commands::give_task::GiveTaskRequest;
use crate::tasks::commands::stop_task::stop_task;
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Asked, Task, TaskNumber, TasksRefusal};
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
use crate::workspace::queries::definitions_in::{DefinitionsIn, definitions_in};
use crate::workspace::queries::file_mark::file_mark;
use crate::workspace::queries::files::files;
use crate::workspace::queries::folder::folder;
use crate::workspace::queries::nodes::{NodesRequest, nodes};
use crate::workspace::queries::read_node::{ReadNodeRequest, read_node};
use crate::workspace::queries::unsaved_files::unsaved_files;
use crate::workspace::{
    Author, Beside, ChangeNumber, Entry, EntryIs, Event, FilePath, FolderPath, HeldNode,
    LastChange, ListedDefinition, NodeLine, NodeNow, Refusal, ToGit,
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
pub(super) type Refused = Box<WireRefusal>;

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
            at,
            place,
        } => add_a_block(
            protocol,
            &document,
            &file,
            node.as_ref(),
            at.as_ref(),
            place,
        ),
        Request::RemoveBlock { document, block } => remove_a_block(protocol, &document, block),
        Request::RemoveAllBlocks { document } => remove_every_block(protocol, &document),
        Request::MoveBlock {
            document,
            block,
            to,
        } => move_a_block(protocol, &document, block, to),
        Request::CloseBlock {
            document,
            block,
            closed,
        } => close_a_block(protocol, &document, block, closed),
        Request::ShrinkBlock { document, block } => shrink_a_block(protocol, &document, block),
        Request::CursorIn { document, block } => cursor_noted(protocol, None, &document, block),
        Request::Files => files_to_pick_from(workspace),
        Request::NodesToAdd { document, file } => {
            nodes_of_a_file_to_add(protocol, &document, &file)
        }
        Request::Find { what, typed } => what_is_found(protocol, what, typed),
        Request::Inside { folders, files } => what_is_inside(protocol, &folders, &files),
        Request::History {
            document,
            block,
            version,
            last_change,
            finding,
            byte,
            most,
        } => {
            let read_at = (last_change, finding);
            let place = place_given(&document, block, &version, read_at, (byte, byte))?;
            versions_of(protocol, HistoryPlace::InABlock(place), most)
        }
        Request::HistoryOfLine { file, line, most } => {
            let file = path(&file)?;
            versions_of(protocol, HistoryPlace::OnALine { file, line }, most)
        }
        Request::VersionLines { version } => lines_of_a_version(protocol, &version),
        Request::BringBack {
            document,
            block,
            version,
            last_change,
            finding,
            byte,
            seen,
            id,
        } => {
            let read_at = (last_change, finding);
            let place = place_given(&document, block, &version, read_at, (byte, byte))?;
            bring_a_version_back(protocol, place, &seen, &id)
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
        Request::ToReview => Ok(what_is_to_review(protocol)),
        Request::Accept { rows } => accept_rows(protocol, &rows),
        Request::Reject { document, rows } => reject_rows(protocol, &document, &rows),
        Request::GiveTask {
            document,
            block,
            version,
            last_change,
            finding,
            range,
            instruction,
        } => {
            let place = place_given(&document, block, &version, (last_change, finding), range)?;
            give_a_task(protocol, Some(place), instruction, Asked::AChange)
        }
        Request::AskQuestion {
            document,
            block,
            version,
            last_change,
            finding,
            range,
            instruction,
        } => {
            let place = place_given(&document, block, &version, (last_change, finding), range)?;
            give_a_task(protocol, Some(place), instruction, Asked::AnAnswer)
        }
        Request::GiveAtNoCode { asked, instruction } => {
            let asked = match asked {
                WireAsked::AChange => Asked::AChange,
                WireAsked::AnAnswer => Asked::AnAnswer,
            };
            give_a_task(protocol, None, instruction, asked)
        }
        Request::GiveBlock { block } => {
            let task = give_block(&protocol.notes, BlockNumber(block)).map_err(notes_refusal)?;
            pass_told_on(protocol);
            Ok(Answer::TaskGiven {
                task: wire_task(task),
            })
        }
        Request::StopTask { task } => {
            stop_task(&protocol.tasks, TaskNumber(task)).map_err(tasks_refusal)?;
            Ok(Answer::TaskStopping)
        }
        Request::ForgetTask { task } => {
            forget_task(&protocol.tasks, TaskNumber(task)).map_err(tasks_refusal)?;
            Ok(Answer::TaskForgotten)
        }
        Request::OpenNotes | Request::OpenNoteBlocks => Err(window_is_older()),
        Request::OpenFlatNotes => {
            open_blocks(&protocol.notes).map_err(notes_refusal)?;
            pass_told_on(protocol);
            Ok(Answer::NoteBlocksOpen)
        }
        Request::SaveNotes => {
            let files = save_notes(&protocol.notes).map_err(notes_refusal)?;
            Ok(saved(files))
        }
        Request::MakeBlockHere { at, what } => make_a_block_here(protocol, at, what),
        Request::PutCodeHere {
            at,
            file,
            node,
            byte,
        } => put_the_code_here(protocol, at, &file, node.as_ref(), byte.as_ref()),
        Request::ShowOffered { block } => show_what_was_offered(protocol, block),
        Request::LookAtTheDisk => {
            look_again(workspace).map_err(wire_refusal)?;
            ask_for_a_reading(&protocol.definitions);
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

/// `Watch`: the document opened, made empty when it was not there. After the reply the connection is told of the tasks
/// that there are.
fn watch(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let now = open_document(&protocol.documents, &name).map_err(documents_refusal)?;
    if !tasks_now(&protocol.tasks).is_empty() {
        push_tasks(protocol);
    }
    Ok(Answer::Document(wire_document(protocol, now)))
}

/// `DocumentText`: the document as it is now.
fn document_of(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let now = document_text(&protocol.documents, &name).map_err(documents_refusal)?;
    Ok(Answer::Document(wire_document(protocol, now)))
}

/// `AddBlock`: the node's whole lines added to the document, and the new block as it is now. Every
/// connection that watches the document is told of it, the one that asked too: the link holds its pushes
/// back until it has the reply.
fn add_a_block(
    protocol: &Protocol,
    document: &str,
    file: &str,
    node: Option<&WireNode>,
    at: Option<&WireByteInFile>,
    place: WirePlace,
) -> Result<Answer, Refused> {
    let request = AddBlockRequest {
        document: document_name(document)?,
        file: path(file)?,
        node: node.map(held_node).transpose()?,
        at: at.map(byte_in_file).transpose()?,
        place: match place {
            WirePlace::Top => Place::Top,
            WirePlace::Bottom => Place::Bottom,
            WirePlace::Below(block) => Place::Below(BlockNumber(block)),
        },
    };
    let added = add_block(&protocol.documents, &request).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockAdded {
        block: wire_block(protocol, added.block),
        at: added.at,
        was_there: added.was_there,
    })
}

fn byte_in_file(at: &WireByteInFile) -> Result<ByteInFile, Refused> {
    Ok(ByteInFile {
        version: hex_start(&at.version)?,
        byte: at.byte,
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
    tell_what_it_turned(protocol, &name);
    Ok(Answer::Undone {
        group: undone.group.0,
        changes: wire_block_changes(undone.changes),
        shown: wire_numbers(&undone.shown),
        stayed_away: wire_numbers(&undone.stayed_away),
        went: wire_numbers(&undone.went),
    })
}

/// `Redo`: the group undone last made again.
fn redo_in(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let redone = redo(&protocol.documents, &name, Author::Person).map_err(documents_refusal)?;
    tell_what_it_turned(protocol, &name);
    Ok(Answer::Redone {
        group: redone.group.0,
        changes: wire_block_changes(redone.changes),
        shown: wire_numbers(&redone.shown),
        stayed_away: wire_numbers(&redone.stayed_away),
        went: wire_numbers(&redone.went),
    })
}

/// Tells of the undo or the redo in the document. One in the notes may have brought a question back whose agent ended while it
/// was away: that is written first, so that no window is told that an agent is still at work.
fn tell_what_it_turned(protocol: &Protocol, document: &DocumentName) {
    if notes_document().is_ok_and(|notes| notes == *document) {
        write_answers(&protocol.notes);
    }
    pass_told_on(protocol);
}

fn wire_numbers(blocks: &[BlockNumber]) -> Vec<u64> {
    blocks.iter().map(|block| block.0).collect()
}

/// `SaveDocument`: each of its files with unsaved edits saved, or refused on its own.
fn save_a_document(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let files =
        save_document(&protocol.documents, &name, Author::Person).map_err(documents_refusal)?;
    Ok(saved(files))
}

fn saved(files: Vec<SavedFile>) -> Answer {
    Answer::DocumentSaved {
        files: files.into_iter().map(wire_saved_file).collect(),
    }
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

/// `RemoveAllBlocks`: every block taken out of the document, which is told of as in `remove_a_block`.
fn remove_every_block(protocol: &Protocol, document: &str) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    remove_all_blocks(&protocol.documents, &name).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::AllBlocksRemoved {
        document: name.to_string(),
    })
}

/// `MoveBlock`: the block moved with its whole exchange, which is told of as in `remove_a_block`.
fn move_a_block(
    protocol: &Protocol,
    document: &str,
    block: u64,
    to: WireDirection,
) -> Result<Answer, Refused> {
    let request = MoveBlockRequest {
        document: document_name(document)?,
        block: BlockNumber(block),
        to: match to {
            WireDirection::Up => Direction::Up,
            WireDirection::Down => Direction::Down,
        },
    };
    move_block(&protocol.documents, &request).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockMoved {
        document: document.to_string(),
        block,
    })
}

/// `CloseBlock`: the block closed to its header or open, which is told of as in `remove_a_block`.
fn close_a_block(
    protocol: &Protocol,
    document: &str,
    block: u64,
    closed: bool,
) -> Result<Answer, Refused> {
    let request = CloseBlockRequest {
        document: document_name(document)?,
        block: BlockNumber(block),
        shut: if closed { Shut::Closed } else { Shut::Open },
    };
    close_block(&protocol.documents, &request).map_err(documents_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockClosed {
        document: document.to_string(),
        block,
        closed,
    })
}

/// `ShrinkBlock`: the blocks shown again that the block took the place of, which is told of as in `remove_a_block`.
fn shrink_a_block(protocol: &Protocol, document: &str, block: u64) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let shown =
        shrink_block(&protocol.documents, &name, BlockNumber(block)).map_err(documents_refusal)?;
    pass_told_on(protocol);
    let shown = shown.into_iter().map(|block| wire_block(protocol, block));
    Ok(Answer::BlockShrunk {
        document: name.to_string(),
        shown: shown.collect(),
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

/// `GiveTask`: an agent started on what the person asks for. Those who watch are told of the task, and of all that
/// becomes of it, by the thread that waits for the news of the tasks.
fn give_a_task(
    protocol: &Protocol,
    place: Option<PlaceInBlockRequest>,
    instruction: String,
    asked: Asked,
) -> Result<Answer, Refused> {
    let request = GiveTaskRequest {
        place,
        instruction,
        asked,
        seen: String::new(),
        goes_on_from: None,
    };
    let task = ask_from_code(&protocol.notes, &request).map_err(tasks_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::TaskGiven {
        task: wire_task(task),
    })
}

/// `MakeBlockHere`: an empty block of the notes to write in. It is told of as in `add_a_block`.
fn make_a_block_here(
    protocol: &Protocol,
    at: Option<u64>,
    what: WireToMake,
) -> Result<Answer, Refused> {
    let request = MakeHereRequest {
        at: at.map(BlockNumber),
        what: match what {
            WireToMake::AText => ToMake::AText,
            WireToMake::AQuestion => ToMake::AQuestion,
            WireToMake::ATask => ToMake::ATask,
        },
    };
    let added = make_here(&protocol.notes, &request).map_err(notes_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockAdded {
        block: wire_block(protocol, added.block),
        at: added.at,
        was_there: added.was_there,
    })
}

/// `PutCodeHere`: code as a block of the notes. It is told of as in `add_a_block`.
fn put_the_code_here(
    protocol: &Protocol,
    at: Option<u64>,
    file: &str,
    node: Option<&WireNode>,
    byte: Option<&WireByteInFile>,
) -> Result<Answer, Refused> {
    let request = PutCodeRequest {
        at: at.map(BlockNumber),
        file: path(file)?,
        node: node.map(held_node).transpose()?,
        byte: byte.map(byte_in_file).transpose()?,
    };
    let added = put_code(&protocol.notes, &request).map_err(notes_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::BlockAdded {
        block: wire_block(protocol, added.block),
        at: added.at,
        was_there: added.was_there,
    })
}

/// `ShowOffered`: what an agent offered, shown in the document `main`. It is told of as in `add_a_block`.
fn show_what_was_offered(protocol: &Protocol, block: u64) -> Result<Answer, Refused> {
    let shown = show_offered_here(&protocol.notes, BlockNumber(block)).map_err(notes_refusal)?;
    pass_told_on(protocol);
    Ok(Answer::OfferedShown {
        first: shown.first.map(|place| WirePlaceShown {
            block: place.block.0,
            line: place.line,
        }),
        gone: shown.gone,
    })
}

/// The refusal of what only a window from before the notes had blocks asks for. It shows the text to the person.
fn window_is_older() -> Refused {
    let text = "this window is older than the core and cannot show the notes: install it again";
    refusal_of("older_window", text.to_string())
}

/// The place that a task, a question or a line of the notes is given at, by what the client read of it.
fn place_given(
    document: &str,
    block: u64,
    version: &str,
    (last_change, finding): (u64, u64),
    (start, end): (usize, usize),
) -> Result<PlaceInBlockRequest, Refused> {
    Ok(PlaceInBlockRequest {
        document: document_name(document)?,
        block: BlockNumber(block),
        version: hex_start(version)?,
        last_change: LastChange::of_number_or_zero(last_change),
        finding: FindingNumber(finding),
        range: start..end,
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
    // The person reads the editor's own files as the notes.
    let theirs = found.iter().filter(|file| !file.is_the_editors_own());
    let paths = theirs.map(|file| file.as_str().to_string());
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

/// `Find`: the definitions, the files or the lines that have what was typed.
fn what_is_found(protocol: &Protocol, what: WireWhat, typed: String) -> Result<Answer, Refused> {
    let request = FindRequest {
        what: match what {
            WireWhat::Definitions => What::Definitions,
            WireWhat::Files => What::Files,
            WireWhat::Lines => What::Lines,
        },
        typed,
        ignored: IgnoredFiles::Found,
    };
    let found = find(&protocol.definitions, &request).map_err(wire_refusal)?;
    Ok(Answer::Found {
        rows: found.rows.into_iter().map(wire_found).collect(),
        complete: found.complete,
        more: found.rest == Rest::LeftOut,
    })
}

fn wire_found(row: FoundRow) -> WireFound {
    WireFound {
        name: row.name,
        word: row.word,
        file: row.file.as_str().to_string(),
        node: row.node.map(wire_node),
        in_name: wire_marks(row.in_name),
        in_file: wire_marks(row.in_file),
        line: row.line.map(wire_found_line),
        ignored: row.to_git == ToGit::Ignored,
    }
}

fn wire_found_line(line: FoundLine) -> WireFoundLine {
    WireFoundLine {
        number: line.number,
        at: WireByteInFile {
            version: line.version.to_string(),
            byte: line.byte,
        },
        piece: line.piece,
        in_piece: wire_marks(line.in_piece),
    }
}

fn wire_marks(marks: Vec<Range<usize>>) -> Vec<(usize, usize)> {
    let marks = marks.into_iter();
    marks.map(|mark| (mark.start, mark.end)).collect()
}

/// The work of one reply to an `Inside`, in bytes that are parsed: about 20 ms, once the last path has gone over it.
const WORK_OF_A_REPLY: u64 = 200_000;

/// Reading a folder takes as long as parsing so many bytes. Each entry in it takes so many more, and so does each
/// definition of a file.
const WORK_OF_A_FOLDER: u64 = 5_000;
const WORK_OF_AN_ENTRY: u64 = 10;

/// The most paths that one `Inside` may name.
const MOST_PATHS: usize = 256;

/// `Inside`: what is in each folder and what is defined in each file. One that is gone or refused says so for itself, so
/// the others are given. The next request of the connection waits for this one, so it does a moment's work and leaves out
/// what it has not come to.
fn what_is_inside(
    protocol: &Protocol,
    folders: &[String],
    files: &[String],
) -> Result<Answer, Refused> {
    let paths = folders.len() + files.len();
    if paths > MOST_PATHS {
        return Err(refusal_of(
            "too_many_paths",
            format!("{paths} paths are more than the {MOST_PATHS} that one request may name."),
        ));
    }
    let mut work_done = 0;
    let folders = until_it_is_enough(folders, &mut work_done, |path| {
        let folder = wire_folder(&protocol.workspace, path);
        let work = work_of(&folder);
        (folder, work)
    });
    let files = until_it_is_enough(files, &mut work_done, |file| {
        wire_file_inside(protocol, file)
    });
    Ok(Answer::Inside { folders, files })
}

/// The answers to `paths` in their order, up to the one with which the `work_done` for this reply is enough. `answered`
/// gives the answer to one and the work that it was. The first path of a reply is answered however much work it is, so
/// whoever asks again for what is left out comes to an end.
fn until_it_is_enough<T>(
    paths: &[String],
    work_done: &mut u64,
    answered: impl Fn(&str) -> (T, u64),
) -> Vec<T> {
    let mut answers = Vec::new();
    for path in paths {
        if *work_done >= WORK_OF_A_REPLY {
            break;
        }
        let (answer, work) = answered(path);
        *work_done += work;
        answers.push(answer);
    }
    answers
}

fn wire_folder(workspace: &Workspace, path: &str) -> WireFolder {
    let with_nothing = |is: &str, reason: Option<String>| WireFolder {
        path: path.to_string(),
        is: is.to_string(),
        entries: Vec::new(),
        more: 0,
        reason,
    };
    match FolderPath::new(path).and_then(|asked| folder(workspace, &asked)) {
        Ok(Some(now)) => WireFolder {
            entries: now.entries.into_iter().map(wire_entry).collect(),
            more: now.more,
            ..with_nothing("there", None)
        },
        Ok(None) => with_nothing("gone", None),
        Err(refusal) => with_nothing("refused", Some(refusal.text())),
    }
}

fn wire_entry(entry: Entry) -> WireEntry {
    let (is, leads_to) = match entry.is {
        EntryIs::Folder => ("folder", None),
        EntryIs::File => ("file", None),
        EntryIs::Link { leads_to } => ("link", Some(leads_to)),
    };
    WireEntry {
        name: entry.name,
        is: is.to_string(),
        ignored: entry.to_git == ToGit::Ignored,
        leads_to,
    }
}

/// What reading `folder` costs, in bytes that could be parsed in the same time.
fn work_of(folder: &WireFolder) -> u64 {
    let entries = folder.entries.len() + folder.more;
    WORK_OF_A_FOLDER + WORK_OF_AN_ENTRY * entries as u64
}

/// What `inside` says of the file, and how much work that was.
fn wire_file_inside(protocol: &Protocol, file: &str) -> (WireFileInside, u64) {
    let with_nothing = |is: &str, reason: Option<String>| WireFileInside {
        file: file.to_string(),
        is: is.to_string(),
        definitions: Vec::new(),
        reason,
    };
    let path = match FilePath::new(file) {
        Ok(path) => path,
        Err(refusal) => return (with_nothing("refused", Some(refusal.text())), 0),
    };
    let (defined, parsed) = defined_in(protocol, &path);
    match defined {
        Ok(DefinitionsIn::Listed(definitions)) => {
            let work = parsed + WORK_OF_AN_ENTRY * definitions.len() as u64;
            let definitions = definitions.into_iter().map(wire_definition_inside);
            let inside = WireFileInside {
                definitions: definitions.collect(),
                ..with_nothing("listed", None)
            };
            (inside, work)
        }
        Ok(DefinitionsIn::DoesNotParse) => (with_nothing("does_not_parse", None), parsed),
        Ok(DefinitionsIn::HasNone) => (with_nothing("has_none", None), 0),
        Err(Refusal::NoSuchFile { .. }) => (with_nothing("gone", None), 0),
        Err(refusal) => (with_nothing("refused", Some(refusal.text())), 0),
    }
}

/// What is defined in `file`, and how many bytes were parsed to know it: none where the file is as the list of the
/// repository has read it.
fn defined_in(protocol: &Protocol, file: &FilePath) -> (Result<DefinitionsIn, Refusal>, u64) {
    if let Some(as_read) = definitions_as_read(&protocol.definitions, file) {
        return (Ok(as_read), 0);
    }
    let workspace = &protocol.workspace;
    let defined = definitions_in(workspace, file, LONGEST_FILE_PARSED);
    let length = match file_mark(workspace, file) {
        Ok(Some(mark)) => mark.length(),
        Ok(None) | Err(_) => 0,
    };
    (defined, length)
}

fn wire_definition_inside(definition: ListedDefinition) -> WireDefinitionInside {
    WireDefinitionInside {
        node: wire_node(definition.node),
        word: definition.word,
        name: definition.name,
        lines: definition.lines,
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

/// `ToReview`: the rows, by the agents that changed them.
fn what_is_to_review(protocol: &Protocol) -> Answer {
    let ToReview {
        run,
        groups,
        followed,
    } = to_review(&protocol.review);
    let tasks = tasks_now(&protocol.tasks);
    let wire_row = |row: Row| {
        let last = followed.get(&row.file).copied();
        wire_review_row(row, last.unwrap_or(LastChange::NoneYet))
    };
    let groups = groups.into_iter().map(|group| WireReviewGroup {
        task: task_of(&group.by, run, &tasks),
        by: group.by.into_iter().map(|by| wire_agent(by, run)).collect(),
        rows: group.rows.into_iter().map(wire_row).collect(),
    });
    Answer::ToReview {
        groups: groups.collect(),
    }
}

/// The number of the task whose agent is all of `by`, if it is one. The number of a session of an earlier run of the core
/// says nothing about the tasks of this one.
fn task_of(by: &[AgentNow], run_now: u64, tasks: &[Task]) -> Option<u64> {
    let [only] = by else {
        return None;
    };
    let is_its_agent = |task: &&Task| task.session == Some(only.agent.session);
    let task = tasks.iter().find(is_its_agent)?;
    (only.agent.run == run_now).then_some(task.number.0)
}

/// `Accept`: the rows reviewed, but for those that changed since they were read. Every connection that watches is told
/// what is left to review in their files, the one that asked after its reply.
fn accept_rows(protocol: &Protocol, rows: &[WireRowSeen]) -> Result<Answer, Refused> {
    let rows = rows_seen(rows)?;
    let decided = accept(&protocol.review, &rows);
    tell_to_review(protocol, &files_of(&rows));
    Ok(Answer::Accepted {
        done: wire_rows_seen(&decided.done),
        changed: wire_rows_seen(&decided.changed),
    })
}

/// `Reject`: what the rows stand for put back, as one step of the history of the document. The connections that watch
/// are told of it as for `Accept`, also when it was refused: the review may have caught up with those files by then, and
/// says nothing more of the changes that it has been through.
fn reject_rows(
    protocol: &Protocol,
    document: &str,
    rows: &[WireRowSeen],
) -> Result<Answer, Refused> {
    let request = RejectRequest {
        document: document_name(document)?,
        rows: rows_seen(rows)?,
    };
    let rejected = reject(&protocol.review, &request);
    pass_told_on(protocol);
    tell_to_review(protocol, &files_of(&request.rows));
    let rejected = rejected.map_err(review_refusal)?;
    let (group, changes) = rejected.typed.map_or((None, Vec::new()), |typed| {
        (Some(typed.group.0), typed.changes)
    });
    Ok(Answer::Rejected {
        done: wire_rows_seen(&rejected.decided.done),
        changed: wire_rows_seen(&rejected.decided.changed),
        refused: rejected.refused.into_iter().map(wire_row_refused).collect(),
        group,
        changes: wire_block_changes(changes),
    })
}

fn files_of(rows: &[RowSeen]) -> BTreeSet<FilePath> {
    rows.iter().map(|row| row.file.clone()).collect()
}

fn rows_seen(rows: &[WireRowSeen]) -> Result<Vec<RowSeen>, Refused> {
    rows.iter().map(row_seen).collect()
}

fn row_seen(row: &WireRowSeen) -> Result<RowSeen, Refused> {
    let seen = Hash::from_digits(&row.seen).ok_or_else(|| bad_row(row))?;
    Ok(RowSeen {
        file: path(&row.file)?,
        hunks: row.hunks.iter().copied().map(HunkNumber).collect(),
        seen: Seen(seen),
    })
}

fn bad_row(row: &WireRowSeen) -> Refused {
    Box::new(WireRefusal {
        reason: "bad_row".to_string(),
        text: format!(
            "`{}` does not say what was read of a row of {}: it takes the 32 hex digits that the row came with.",
            row.seen, row.file
        ),
        now: None,
        files: Vec::new(),
    })
}

fn wire_rows_seen(rows: &[RowSeen]) -> Vec<WireRowSeen> {
    rows.iter().map(wire_row_seen).collect()
}

fn wire_row_seen(row: &RowSeen) -> WireRowSeen {
    WireRowSeen {
        file: row.file.as_str().to_string(),
        hunks: row.hunks.iter().map(|number| number.0).collect(),
        seen: row.seen.0.to_string(),
    }
}

fn wire_row_refused(refused: RowRefused) -> WireRowRefused {
    WireRowRefused {
        row: wire_row_seen(&refused.row),
        refusal: *wire_refusal(refused.refusal),
    }
}

fn wire_agent(by: AgentNow, run_now: u64) -> WireAgent {
    let since_1970 = by.first_change.duration_since(UNIX_EPOCH);
    WireAgent {
        session: by.agent.session.get(),
        client: by.client,
        // A clock set before 1970 gives 0.
        first_change: since_1970.map_or(0, |time| time.as_secs()),
        of_this_run: by.agent.run == run_now,
    }
}

fn wire_review_row(row: Row, followed: LastChange) -> WireReviewRow {
    WireReviewRow {
        file: row.file.as_str().to_string(),
        change: followed.number_or_zero(),
        what: wire_row_is(row.what),
        lines: row.lines,
        hunks: row.hunks.into_iter().map(wire_hunk).collect(),
        seen: row.seen.0.to_string(),
    }
}

fn wire_row_is(what: RowIs) -> WireRowIs {
    match what {
        RowIs::Definition { word, name } => WireRowIs::Definition { word, name },
        RowIs::RestOfFile => WireRowIs::RestOfFile,
        RowIs::NewFile => WireRowIs::NewFile,
        RowIs::DeletedFile => WireRowIs::DeletedFile,
        RowIs::Renamed { from } => WireRowIs::Renamed {
            from: from.as_str().to_string(),
        },
    }
}

fn wire_hunk(hunk: Hunk) -> WireHunk {
    let Seen(seen) = Seen::of(std::slice::from_ref(&hunk));
    WireHunk {
        number: hunk.number.0,
        first_line: hunk.first_line,
        new: hunk.new,
        old: hunk.old,
        seen: seen.to_string(),
    }
}

/// A refusal of the review feature, as the reply carries it: `not_now`, or that of the documents.
fn review_refusal(refusal: ReviewRefusal) -> Refused {
    match refusal {
        ReviewRefusal::Documents(refusal) => documents_refusal(refusal),
        ReviewRefusal::NotNow => refusal_of("not_now", refusal.text()),
    }
}

/// A refusal of the tasks feature, as the reply carries it: its own reason, or that of the documents.
fn tasks_refusal(refusal: TasksRefusal) -> Refused {
    let reason = match refusal {
        TasksRefusal::Documents(refusal) => return documents_refusal(refusal),
        TasksRefusal::TooMany => "too_many_tasks",
        TasksRefusal::BadInstruction => "bad_instruction",
        TasksRefusal::NoSuchTask { .. } => "no_such_task",
        TasksRefusal::StillWorking { .. } => "task_still_working",
        TasksRefusal::NotStarted(NotStarted::NotFound) => "program_not_found",
        TasksRefusal::NotStarted(NotStarted::NotOnThisSystem) => "not_on_this_system",
        TasksRefusal::NotStarted(NotStarted::Failed) => "program_not_started",
        TasksRefusal::Closing => "closing",
    };
    refusal_of(reason, refusal.text())
}

/// A refusal of the notes feature, as the reply carries it: that of the workspace.
fn notes_refusal(refusal: NotesRefusal) -> Refused {
    let reason = match refusal {
        NotesRefusal::Workspace(refusal) => return wire_refusal(refusal),
        NotesRefusal::Documents(refusal) => return documents_refusal(refusal),
        NotesRefusal::Tasks(refusal) => return tasks_refusal(refusal),
        NotesRefusal::APartIsShown { .. } => "a_part_is_shown",
        NotesRefusal::AsksForNothing => "asks_for_nothing",
        NotesRefusal::AtWork { .. } => "at_work",
        NotesRefusal::DoneAlready => "done_already",
        NotesRefusal::NothingOffered => "nothing_offered",
    };
    refusal_of(reason, refusal.text())
}

/// A refusal that is all said by its reason and its text.
pub(super) fn refusal_of(reason: &str, text: String) -> Refused {
    Box::new(WireRefusal {
        reason: reason.to_string(),
        text,
        now: None,
        files: Vec::new(),
    })
}

fn document_name(name: &str) -> Result<DocumentName, Refused> {
    DocumentName::new(name).map_err(documents_refusal)
}

/// A refusal of the documents feature, as the reply carries it: its own reason, or for a refusal
/// of the workspace that one's reason.
pub(super) fn documents_refusal(refusal: DocumentsRefusal) -> Refused {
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
        DocumentsRefusal::KeptAsItIs { .. } => "kept_as_it_is",
        DocumentsRefusal::OutsideTheBlock { .. } => "outside_the_block",
        DocumentsRefusal::NotReadYet { .. } => "not_read_yet",
        DocumentsRefusal::DefinitionChanged => "node_changed",
        DocumentsRefusal::GroupClosed { .. } => "group_closed",
        DocumentsRefusal::NothingToUndo => "nothing_to_undo",
        DocumentsRefusal::NothingToRedo => "nothing_to_redo",
        DocumentsRefusal::NothingToGoBackTo { .. } => "nothing_to_go_back_to",
        DocumentsRefusal::NowhereToMove { .. } => "nowhere_to_move",
        DocumentsRefusal::HasNoRole { .. } => "has_no_role",
        DocumentsRefusal::NoWhy => "no_why",
        DocumentsRefusal::TooManyBlocks { .. } => "too_many_blocks",
        DocumentsRefusal::NoBlocksNamed => "no_blocks_named",
        DocumentsRefusal::TooManyOffered { .. } => "too_many_offered",
        DocumentsRefusal::OnlyThePerson => "only_the_person",
        DocumentsRefusal::PersonIsIn { .. } => "person_is_in",
        DocumentsRefusal::CursorNotKnown { .. } => "cursor_not_known",
        DocumentsRefusal::NotShownThere { .. } => "not_shown_there",
        DocumentsRefusal::Workspace(refusal) => reason_of(refusal),
    }
}

/// `CursorIn`: the cursor of the window behind a connection noted, where `window` is the number that the connection has as
/// one. A connection that watches no document has none, and is refused as `not_shown_there`.
pub(super) fn cursor_noted(
    protocol: &Protocol,
    window: Option<WindowNumber>,
    document: &str,
    block: Option<u64>,
) -> Result<Answer, Refused> {
    let name = document_name(document)?;
    let cursor = block.map_or(CursorOfAWindow::InNoBlock, |block| {
        CursorOfAWindow::In(BlockNumber(block))
    });
    let noted = match window {
        Some(window) => note_cursor(&protocol.documents, &name, window, cursor),
        None => Err(DocumentsRefusal::NotShownThere { name }),
    };
    noted.map_err(documents_refusal)?;
    Ok(Answer::CursorNoted)
}

fn wire_document(protocol: &Protocol, now: DocumentNow) -> WireDocument {
    let blocks = now.blocks.into_iter();
    WireDocument {
        name: now.name.to_string(),
        list: now.list.0,
        blocks: blocks.map(|block| wire_block(protocol, block)).collect(),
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

pub(super) fn wire_block_changes(changes: Vec<BlockChange>) -> Vec<WireBlockChange> {
    changes.into_iter().map(wire_block_change).collect()
}

fn wire_edit(edit: BlockEdit) -> WireEdit {
    WireEdit {
        range: (edit.range.start, edit.range.end),
        text: edit.text,
    }
}

/// A block as a reply and a push both carry it.
pub(super) fn wire_block(protocol: &Protocol, block: BlockNow) -> WireBlock {
    let (state, reason) = wire_state(&block.state);
    let marked = Some(lines_to_review(&protocol.review, &block.file))
        .filter(|marked| marked.change == block.last_change);
    let (to_review, taken_out) = marked
        .map(|marked| (marked.lines, marked.taken_out))
        .unwrap_or_default();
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
        to_review,
        taken_out,
        brought: block
            .brought
            .map(|brought| Box::new(wire_brought(protocol, &brought))),
        role: block.role.map(|role| Box::new(wire_role(role, block.shut))),
    }
}

fn wire_brought(protocol: &Protocol, brought: &Brought) -> WireBrought {
    let is_its_agent = |task: &Task| task.session.is_some() && task.session == brought.session;
    let tasks = tasks_now(&protocol.tasks);
    WireBrought {
        by: brought.name.clone(),
        task: tasks
            .into_iter()
            .find(is_its_agent)
            .map(|task| task.number.0),
        why: brought.why.as_str().to_string(),
    }
}

fn wire_role(role: Role, shut: Shut) -> WireRole {
    let of = role.kind.of();
    let (kind, asking) = match role.kind {
        RoleKind::Text => ("text", None),
        RoleKind::Question(asking) => ("question", Some(asking)),
        RoleKind::Task(asking) => ("task", Some(asking)),
        RoleKind::Answer { .. } => ("answer", None),
        RoleKind::Code { .. } => ("code", None),
    };
    let changed = asking.as_ref().map_or(0, |it| it.changed);
    let offered = asking.as_ref().map_or(0, |it| it.offered.len());
    let sent = asking.as_ref().and_then(|it| it.sent);
    let (state, place) = asking.map(|it| (it.state, it.place)).unzip();
    let (state, at, why) = state.map_or((None, None, None), wire_asking_state);
    WireRole {
        kind: kind.to_string(),
        of: of.map(|number| number.0),
        closed: shut == Shut::Closed,
        state,
        at,
        why,
        place: place.flatten().map(|place| WirePlaceAsked {
            file: place.file.to_string(),
            lines: place.lines,
        }),
        changed,
        offered,
        sent: sent.map(|sent| WireSent {
            bytes: sent.bytes,
            at: in_seconds(sent.at),
        }),
    }
}

/// The state's name on the wire, when it began, and for a failed one what went wrong.
fn wire_asking_state(state: AskingState) -> (Option<String>, Option<u64>, Option<String>) {
    let (name, at, why) = match state {
        AskingState::Open => ("open", None, None),
        AskingState::AtWork { since } => ("at_work", Some(since), None),
        // Its conversation is told to nobody.
        AskingState::Done { at, .. } => ("done", at, None),
        AskingState::Failed { at, why } => ("failed", at, Some(why)),
    };
    (Some(name.to_string()), at.map(in_seconds), why)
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
        Refusal::EditorsOwn { .. } => "editors_own",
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
        Event::FileRenamed {
            from, to, author, ..
        } => WireEvent {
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
