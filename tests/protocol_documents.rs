//! `protocol`'s `answer` for the documents requests: `Watch`, `DocumentText` and `AddBlock` each
//! reach one call of the documents feature. Everything is in memory over version A of
//! `fixed_clock.rs`.

mod support;

use std::sync::Arc;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireBlock, WireBlockChange, WireBlockEdit, WireByteInFile, WireNode,
    WirePlace,
};
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use support::watched_core::WatchedCore;
use support::{A_PATH, NOW_COMMENTED, VERSION_A};

fn protocol_with_version_a() -> (Protocol, TestDisk) {
    let (protocol, disk, _) = protocol_with_version_a_and_its_workspace();
    (protocol, disk)
}

fn protocol_with_version_a_and_its_workspace() -> (Protocol, TestDisk, Arc<Workspace>) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let clock = FixedClock::at(std::time::SystemTime::UNIX_EPOCH);
    let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let definitions = support::definitions_over(&workspace);
    let protocol = Protocol::in_memory(
        Arc::clone(&workspace),
        agents,
        documents,
        definitions,
        review,
        tasks,
    );
    (protocol, disk, workspace)
}

/// The core is told that something changed on the disk, and takes it in.
fn taken_in(workspace: &Workspace, disk: &TestDisk) {
    disk.tell_something_changed();
    while take_in_from_disk(workspace) == Ok(MoreWaits::Yes) {}
}

fn watch(name: &str) -> Request {
    Request::Watch {
        document: name.to_string(),
        progress: true,
    }
}

/// The file's own node and `now`, each as the core reads it.
fn node_at(protocol: &Protocol, position: u32) -> WireNode {
    let request = Request::Nodes {
        file: A_PATH.to_string(),
        kind: None,
        lines: Some((1, 38)),
    };
    let Reply::Ok(Answer::Nodes(lines)) = answer(protocol, request) else {
        panic!("expected the nodes");
    };
    lines
        .into_iter()
        .find(|line| line.node.position == position)
        .unwrap()
        .node
}

/// Adds the node at `position` to `document`, which is opened first: a block is added only to a
/// document that exists.
fn add(protocol: &Protocol, document: &str, position: u32, place: WirePlace) -> Reply {
    answer(protocol, watch(document));
    let request = Request::AddBlock {
        document: document.to_string(),
        file: A_PATH.to_string(),
        node: Some(node_at(protocol, position)),
        at: None,
        place,
    };
    answer(protocol, request)
}

fn refusal_of(reply: &Reply) -> (&str, &str) {
    let Reply::Refused(refusal) = reply else {
        panic!("expected a refusal, got {reply:?}");
    };
    (&refusal.reason, &refusal.text)
}

#[test]
fn watch_makes_a_document_with_no_blocks() {
    let (protocol, _disk) = protocol_with_version_a();

    let Reply::Ok(Answer::Document(document)) = answer(&protocol, watch("notes")) else {
        panic!("expected the document");
    };

    assert_eq!(document.name, "notes");
    assert!(document.blocks.is_empty());
    let Reply::Ok(Answer::Document(again)) = answer(
        &protocol,
        Request::DocumentText {
            document: "notes".to_string(),
        },
    ) else {
        panic!("expected the document");
    };
    assert_eq!(again, document);
}

#[test]
fn the_text_of_a_document_never_watched_is_refused() {
    let (protocol, _disk) = protocol_with_version_a();

    let reply = answer(
        &protocol,
        Request::DocumentText {
            document: "notes".to_string(),
        },
    );

    assert_eq!(refusal_of(&reply).0, "no_such_document");
}

#[test]
fn the_text_of_main_on_a_fresh_protocol_is_a_document_with_no_blocks() {
    let (protocol, _disk) = protocol_with_version_a();

    let reply = answer(
        &protocol,
        Request::DocumentText {
            document: "main".to_string(),
        },
    );

    let Reply::Ok(Answer::Document(document)) = reply else {
        panic!("expected the document, got {reply:?}");
    };
    assert_eq!(document.name, "main");
    assert!(document.blocks.is_empty());
}

#[test]
fn adding_the_whole_file_at_the_top_gives_a_shown_block() {
    let (protocol, _disk) = protocol_with_version_a();

    let Reply::Ok(Answer::BlockAdded { block, .. }) = add(&protocol, "main", 0, WirePlace::Top)
    else {
        panic!("expected the block");
    };

    assert_eq!(block.number, 1);
    assert_eq!(block.file, A_PATH);
    assert_eq!(block.state, "shown");
    assert_eq!(block.reason, None);
    assert_eq!(block.lines, (1, 38));
    assert_eq!(block.text, VERSION_A);
    assert_eq!(block.version.len(), 32);
    assert!(block.version.starts_with("5613ed51"));
    assert!(!block.unsaved);
}

#[test]
fn a_node_that_a_block_shows_is_answered_with_that_block() {
    let (protocol, _disk) = protocol_with_version_a();
    add(&protocol, "main", 0, WirePlace::Top);

    let reply = add(&protocol, "main", 106, WirePlace::Below(1));

    let Reply::Ok(Answer::BlockAdded {
        block,
        at,
        was_there,
    }) = reply
    else {
        panic!("expected the block, got {reply:?}");
    };
    assert_eq!((block.number, at, was_there), (1, 990, true));
}

/// A client of before says nothing of a node that is left out, and a place below a block is a number.
#[test]
fn an_add_of_a_whole_file_below_a_block_is_read_from_json() {
    let line = r#"{"ask":"add_block","document":"main","file":"a.rs","place":{"below":3}}"#;

    let read: Request = serde_json::from_str(line).unwrap();

    let expected = Request::AddBlock {
        document: "main".to_string(),
        file: "a.rs".to_string(),
        node: None,
        at: None,
        place: WirePlace::Below(3),
    };
    assert_eq!(read, expected);
}

#[test]
fn an_add_for_a_place_reads_as_json() {
    let line = r#"{"ask":"add_block","document":"main","file":"a.rs","node":null,"at":{"version":"5613ed51","byte":1028},"place":"top"}"#;
    let request = Request::AddBlock {
        document: "main".to_string(),
        file: "a.rs".to_string(),
        node: None,
        at: Some(WireByteInFile {
            version: "5613ed51".to_string(),
            byte: 1_028,
        }),
        place: WirePlace::Top,
    };

    assert_eq!(serde_json::from_str::<Request>(line).unwrap(), request);
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
}

#[test]
fn an_add_for_a_place_goes_to_it_or_says_that_the_text_changed() {
    let (protocol, _disk) = protocol_with_version_a();
    let add_for = |version: &str| {
        let request = Request::AddBlock {
            document: "main".to_string(),
            file: A_PATH.to_string(),
            node: Some(node_at(&protocol, 106)),
            at: Some(WireByteInFile {
                version: version.to_string(),
                byte: 1_028,
            }),
            place: WirePlace::Top,
        };
        answer(&protocol, request)
    };

    assert_eq!(refusal_of(&add_for("00000000")).0, "text_changed");
    assert_eq!(refusal_of(&add_for("5613")).0, "bad_node");
    let reply = add_for("5613ed51");
    let Reply::Ok(Answer::BlockAdded { block, at, .. }) = reply else {
        panic!("expected the block, got {reply:?}");
    };
    assert!(block.text[at..].starts_with("self.time\n"));
}

#[test]
fn digits_that_are_not_hex_are_a_bad_node() {
    let (protocol, _disk) = protocol_with_version_a();
    let request = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: Some(WireNode {
            position: 0,
            version: "zzzzzzzz".to_string(),
            hash: "76887934".to_string(),
        }),
        at: None,
        place: WirePlace::Top,
    };

    let reply = answer(&protocol, request);

    assert_eq!(refusal_of(&reply).0, "bad_node");
}

#[test]
fn a_bad_document_name_is_refused() {
    let (protocol, _disk) = protocol_with_version_a();

    let reply = answer(&protocol, watch("Main!"));

    assert_eq!(refusal_of(&reply).0, "bad_document_name");
}

#[test]
fn a_block_whose_file_is_gone_reads_lost() {
    let (protocol, disk, workspace) = protocol_with_version_a_and_its_workspace();
    add(&protocol, "main", 0, WirePlace::Top);
    disk.delete(A_PATH);
    taken_in(&workspace, &disk);

    let Reply::Ok(Answer::Document(document)) = answer(&protocol, watch("main")) else {
        panic!("expected the document");
    };

    let json = serde_json::to_string(&document.blocks[0]).unwrap();
    assert!(json.contains(r#""state":"lost""#), "{json}");
    assert!(!json.contains("reason"), "{json}");
}

#[test]
fn a_block_whose_file_is_not_utf8_reads_unreadable_with_its_reason() {
    let (protocol, disk, workspace) = protocol_with_version_a_and_its_workspace();
    add(&protocol, "main", 0, WirePlace::Top);
    disk.write_bytes(A_PATH, &[0x66, 0xff, 0x0a]);
    taken_in(&workspace, &disk);

    let Reply::Ok(Answer::Document(document)) = answer(&protocol, watch("main")) else {
        panic!("expected the document");
    };

    let json = serde_json::to_string(&document.blocks[0]).unwrap();
    assert!(json.contains(r#""state":"unreadable""#), "{json}");
    assert!(json.contains(r#""reason":""#), "{json}");
    assert!(json.contains("UTF-8"), "{json}");
}

#[test]
fn the_watch_request_is_one_line_of_json() {
    let json = serde_json::to_string(&watch("main")).unwrap();

    assert_eq!(json, r#"{"ask":"watch","document":"main","progress":true}"#);
}

/// The versions of the design's example: A, and B, which has `(` typed at byte 1,037 of A.
const A: &str = "5613ed51abcf9b64049bfbf8309a7715";
const B: &str = "769010e9";

/// Version A as block 1 of `main`, and that block.
fn block_of_version_a(protocol: &Protocol) -> WireBlock {
    match add(protocol, "main", 0, WirePlace::Top) {
        Reply::Ok(Answer::BlockAdded { block, .. }) => block,
        other => panic!("expected the block, got {other:?}"),
    }
}

/// `text` in place of the bytes `range` of `block`, as `block` was read.
fn edit_of(block: &WireBlock, range: (usize, usize), text: &str) -> WireBlockEdit {
    WireBlockEdit {
        block: block.number,
        version: block.version.clone(),
        last_change: block.last_change,
        finding: block.finding,
        range,
        text: text.to_string(),
    }
}

fn type_in(protocol: &Protocol, edits: Vec<WireBlockEdit>, group: Option<u64>) -> Reply {
    let request = Request::TypeInBlocks {
        document: "main".to_string(),
        edits,
        group,
    };
    answer(protocol, request)
}

fn undo(protocol: &Protocol) -> Reply {
    answer(
        protocol,
        Request::Undo {
            document: "main".to_string(),
        },
    )
}

fn redo(protocol: &Protocol) -> Reply {
    answer(
        protocol,
        Request::Redo {
            document: "main".to_string(),
        },
    )
}

fn save_main(protocol: &Protocol) -> Reply {
    answer(
        protocol,
        Request::SaveDocument {
            document: "main".to_string(),
        },
    )
}

#[test]
fn a_key_typed_and_its_reply_are_one_line_of_json_each() {
    let (protocol, _disk) = protocol_with_version_a();
    block_of_version_a(&protocol);
    let asked = concat!(
        r#"{"ask":"type_in_blocks","document":"main","edits":["#,
        r#"{"block":1,"version":"5613ed51abcf9b64049bfbf8309a7715","last_change":0,"finding":0,"#,
        r#""range":[1037,1037],"text":"("}],"group":null}"#
    );
    let request: Request = serde_json::from_str(asked).unwrap();
    assert_eq!(serde_json::to_string(&request).unwrap(), asked);

    let reply = serde_json::to_string(&answer(&protocol, request)).unwrap();

    assert_eq!(
        reply,
        concat!(
            r#"{"ok":{"typed":{"group":1,"made":[{"block":1,"number":1}],"changes":["#,
            r#"{"block":1,"number":1,"old":"5613ed51abcf9b64049bfbf8309a7715","#,
            r#""new":"769010e94c15837a9c9d0ae938fa51fc","finding":0,"author":"person","#,
            r#""edits":[{"range":[1037,1037],"text":"("}],"lines":[1,38]}]}}}"#
        )
    );
}

/// `later` is typed below `now` and divided off. The edit has the last change but no finding, as a client
/// from before they were counted sends it: byte 70 is one of the text before the split, 11 in `later`.
#[test]
fn an_edit_without_a_finding_is_read_as_before_the_first() {
    let core = WatchedCore::in_memory();
    let Reply::Ok(Answer::BlockAdded { block, .. }) =
        add(&core.protocol, "main", 106, WirePlace::Top)
    else {
        panic!("expected the block");
    };
    let later = "\n    fn later(&self) {}\n";
    type_in(&core.protocol, vec![edit_of(&block, (58, 58), later)], None);
    core.pass_on();
    settle(&core.workspace, &FilePath::new(A_PATH).unwrap()).unwrap();
    core.pass_on();
    let divided = blocks_of_main(&core.protocol);

    let left_out = format!(
        r#"{{"block":1,"version":"{}","last_change":1,"range":[70,70],"text":"x"}}"#,
        divided[0].version
    );
    let edit: WireBlockEdit = serde_json::from_str(&left_out).unwrap();
    let typed = type_in(&core.protocol, vec![edit], None);

    assert_eq!(divided.len(), 2);
    assert!(divided.iter().all(|block| block.finding == 1));
    assert!(
        matches!(typed, Reply::Ok(Answer::Typed { .. })),
        "{typed:?}"
    );
    let blocks = blocks_of_main(&core.protocol);
    assert_eq!(blocks[0].text, divided[0].text);
    assert_eq!(blocks[1].text, "    fn latexr(&self) {}\n");
}

fn blocks_of_main(protocol: &Protocol) -> Vec<WireBlock> {
    match answer(protocol, watch("main")) {
        Reply::Ok(Answer::Document(document)) => document.blocks,
        other => panic!("expected the document, got {other:?}"),
    }
}

#[test]
fn a_group_left_out_is_a_new_one() {
    let left_out = r#"{"ask":"type_in_blocks","document":"main","edits":[]}"#;

    let request: Request = serde_json::from_str(left_out).unwrap();

    assert!(matches!(request, Request::TypeInBlocks { group: None, .. }));
}

#[test]
fn undo_and_redo_name_the_group_and_its_changes() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    type_in(&protocol, vec![edit_of(&block, (1037, 1037), "(")], None);
    // The next key of the same group is measured in the text the first one left.
    let next_key = WireBlockEdit {
        version: B.to_string(),
        last_change: 1,
        ..edit_of(&block, (1038, 1038), ")")
    };
    let Reply::Ok(Answer::Typed { group, .. }) = type_in(&protocol, vec![next_key], Some(1)) else {
        panic!("expected the second key");
    };

    let undone = undo(&protocol);
    let redone = redo(&protocol);

    assert_eq!(group, 1);
    let Reply::Ok(Answer::Undone { group, changes, .. }) = undone else {
        panic!("expected an undo, got {undone:?}");
    };
    assert_eq!((group, numbers(&changes)), (1, vec![3, 4]));
    assert_eq!(changes[1].new, A);
    let Reply::Ok(Answer::Redone { group, changes, .. }) = redone else {
        panic!("expected a redo, got {redone:?}");
    };
    assert_eq!((group, numbers(&changes)), (1, vec![5, 6]));
    assert!(changes[1].new.starts_with("f7dc094e"));
}

fn numbers(changes: &[WireBlockChange]) -> Vec<u64> {
    changes.iter().map(|change| change.number).collect()
}

#[test]
fn a_blocks_last_change_is_0_until_its_file_is_changed() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    type_in(&protocol, vec![edit_of(&block, (1037, 1037), "(")], None);

    let Reply::Ok(Answer::Document(document)) = answer(&protocol, watch("main")) else {
        panic!("expected the document");
    };

    assert_eq!(block.last_change, 0);
    assert_eq!(document.blocks[0].last_change, 1);
    assert!(document.blocks[0].version.starts_with(B));
}

#[test]
fn a_save_says_what_became_of_each_file() {
    let (protocol, disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    assert_eq!(
        save_main(&protocol),
        Reply::Ok(Answer::DocumentSaved { files: vec![] })
    );
    type_in(&protocol, vec![edit_of(&block, (1037, 1037), "(")], None);

    let Reply::Ok(Answer::DocumentSaved { files: saved }) = save_main(&protocol) else {
        panic!("expected a save");
    };
    type_in(&protocol, vec![edit_of(&block, (0, 0), "x")], None);
    disk.write(A_PATH, "changed elsewhere\n");
    let Reply::Ok(Answer::DocumentSaved { files: refused }) = save_main(&protocol) else {
        panic!("expected a reply with a file refused");
    };

    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].file, A_PATH);
    assert!(saved[0].version.as_ref().unwrap().starts_with(B));
    assert_eq!(saved[0].refusal, None);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].version, None);
    let refusal = refused[0].refusal.as_ref().unwrap();
    assert_eq!(refusal.reason, "changed_on_disk");
}

#[test]
fn each_refusal_of_typing_has_its_reason() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    let key = |range| edit_of(&block, range, "x");
    let of_block_9 = WireBlockEdit {
        block: 9,
        ..key((0, 0))
    };
    let of_no_version = WireBlockEdit {
        version: "zzzzzzzz".to_string(),
        ..key((0, 0))
    };
    let of_another_time = WireBlockEdit {
        last_change: 7,
        ..key((0, 0))
    };
    let refused = [
        (vec![of_block_9], None, "no_such_block"),
        (vec![of_no_version], None, "bad_node"),
        (vec![of_another_time], None, "text_changed"),
        (vec![key((0, 2000))], None, "no_such_range"),
        (vec![key((5, 4))], None, "no_such_range"),
        (vec![key((0, 4)), key((2, 6))], None, "edits_overlap"),
        (vec![key((0, 0))], Some(3), "group_closed"),
    ];

    for (edits, group, reason) in refused {
        let reply = type_in(&protocol, edits, group);
        assert_eq!(refusal_of(&reply).0, reason);
    }
}

#[test]
fn an_edit_past_the_end_of_a_part_of_a_file_is_outside_the_block() {
    let (protocol, _disk) = protocol_with_version_a();
    let Reply::Ok(Answer::BlockAdded { block, .. }) = add(&protocol, "main", 106, WirePlace::Top)
    else {
        panic!("expected the block of `now`");
    };
    let past_its_end = (0, block.text.len() + 1);

    let reply = type_in(&protocol, vec![edit_of(&block, past_its_end, "x")], None);

    assert_eq!(refusal_of(&reply).0, "outside_the_block");
}

#[test]
fn each_refusal_of_undo_and_redo_has_its_reason() {
    let (protocol, disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    assert_eq!(refusal_of(&undo(&protocol)).0, "nothing_to_undo");
    assert_eq!(refusal_of(&redo(&protocol)).0, "nothing_to_redo");

    // `x` typed in `now`, and then all of `now` replaced: the replace is in the way of the undo.
    type_in(&protocol, vec![edit_of(&block, (1037, 1037), "x")], None);
    let replace = Request::ReplaceNode {
        file: A_PATH.to_string(),
        node: node_at(&protocol, 106),
        text: NOW_COMMENTED.to_string(),
    };
    assert!(matches!(answer(&protocol, replace), Reply::Ok(_)));
    assert_eq!(refusal_of(&undo(&protocol)).0, "changed_since");

    disk.delete(A_PATH);
    let discard = Request::DiscardEdits {
        file: A_PATH.to_string(),
    };
    answer(&protocol, discard);
    let reply = type_in(&protocol, vec![edit_of(&block, (0, 0), "x")], None);
    assert_eq!(refusal_of(&reply).0, "block_not_shown");
}

#[test]
fn typing_undo_redo_and_save_need_a_document() {
    let (protocol, _disk) = protocol_with_version_a();
    let document = || "notes".to_string();
    let requests = [
        Request::TypeInBlocks {
            document: document(),
            edits: vec![],
            group: None,
        },
        Request::Undo {
            document: document(),
        },
        Request::Redo {
            document: document(),
        },
        Request::SaveDocument {
            document: document(),
        },
        Request::RemoveAllBlocks {
            document: document(),
        },
    ];

    for request in requests {
        let reply = answer(&protocol, request);
        assert_eq!(refusal_of(&reply).0, "no_such_document");
    }
}

fn remove_from_main(protocol: &Protocol, block: u64) -> Reply {
    let request = Request::RemoveBlock {
        document: "main".to_string(),
        block,
    };
    answer(protocol, request)
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

#[test]
fn each_new_request_is_one_line_of_json() {
    let remove = Request::RemoveBlock {
        document: "main".to_string(),
        block: 1,
    };
    let nodes = Request::NodesToAdd {
        document: "main".to_string(),
        file: "src/a.rs".to_string(),
    };

    assert_eq!(
        json(&remove),
        r#"{"ask":"remove_block","document":"main","block":1}"#
    );
    assert_eq!(json(&Request::Files), r#"{"ask":"files"}"#);
    assert_eq!(
        json(&nodes),
        r#"{"ask":"nodes_to_add","document":"main","file":"src/a.rs"}"#
    );
}

#[test]
fn a_block_is_removed_with_its_edits_unsaved_and_the_next_save_names_its_file() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    type_in(&protocol, vec![edit_of(&block, (1037, 1037), "(")], None);

    let removed = remove_from_main(&protocol, 1);
    let saved = save_main(&protocol);

    assert_eq!(
        json(&removed),
        r#"{"ok":{"block_removed":{"document":"main","block":1}}}"#
    );
    assert!(blocks_of_main(&protocol).is_empty());
    let Reply::Ok(Answer::DocumentSaved { files }) = saved else {
        panic!("expected what was saved, got {saved:?}");
    };
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file, A_PATH);
    assert_eq!(files[0].refusal, None);
}

#[test]
fn all_blocks_are_removed_by_one_request_and_brought_back_by_one_undo() {
    let (protocol, _disk) = protocol_with_version_a();
    block_of_version_a(&protocol);
    let remove = Request::RemoveAllBlocks {
        document: "main".to_string(),
    };
    assert_eq!(
        json(&remove),
        r#"{"ask":"remove_all_blocks","document":"main"}"#
    );

    let removed = answer(&protocol, remove);

    assert_eq!(
        json(&removed),
        r#"{"ok":{"all_blocks_removed":{"document":"main"}}}"#
    );
    assert!(blocks_of_main(&protocol).is_empty());
    undo(&protocol);
    assert_eq!(blocks_of_main(&protocol).len(), 1);
}

/// Node 106 is `now`.
#[test]
fn a_whole_file_goes_back_to_its_block_by_one_line_of_json() {
    let (protocol, _disk) = protocol_with_version_a();
    add(&protocol, "main", 106, WirePlace::Bottom);
    block_of_version_a(&protocol);
    let shrink = r#"{"ask":"shrink_block","document":"main","block":2}"#;
    let request: Request = serde_json::from_str(shrink).unwrap();
    assert_eq!(json(&request), shrink);

    let shrunk = answer(&protocol, request.clone());
    let again = answer(&protocol, request);

    let Reply::Ok(Answer::BlockShrunk { document, shown }) = shrunk else {
        panic!("expected the blocks, got {shrunk:?}");
    };
    assert_eq!(document, "main");
    assert_eq!(shown, blocks_of_main(&protocol));
    assert_eq!((shown[0].number, shown[0].lines), (1, (35, 37)));
    assert_eq!(refusal_of(&again).0, "no_such_block");
}

#[test]
fn a_block_that_took_the_place_of_none_is_not_shrunk() {
    let (protocol, _disk) = protocol_with_version_a();
    block_of_version_a(&protocol);
    let request = Request::ShrinkBlock {
        document: "main".to_string(),
        block: 1,
    };

    let reply = answer(&protocol, request);

    assert_eq!(refusal_of(&reply).0, "nothing_to_go_back_to");
}

/// `now` is asked for by the byte of `self.time`, 1,030 of the file, and deleted by the node that the reply names.
#[test]
fn a_definition_is_asked_for_and_deleted_by_one_line_of_json_each() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    let line = format!(
        r#"{{"ask":"definition_at","document":"main","block":1,"version":"{}","last_change":0,"byte":1030}}"#,
        &block.version[..8]
    );

    let reply = answer(&protocol, serde_json::from_str(&line).unwrap());

    let Reply::Ok(Answer::Definition { found: Some(found) }) = &reply else {
        panic!("expected a definition, got {reply:?}");
    };
    assert_eq!((&*found.word, &*found.name), ("fn", "now"));
    assert_eq!((&*found.file, found.lines), (A_PATH, (35, 37)));
    let line = format!(
        r#"{{"ask":"delete_definition","document":"main","file":"{A_PATH}","node":{},"lines_hash":{}}}"#,
        json(&found.node),
        json(&found.lines_hash)
    );
    let reply = answer(&protocol, serde_json::from_str(&line).unwrap());
    let Reply::Ok(Answer::DefinitionDeleted {
        group,
        changes,
        lines,
    }) = reply
    else {
        panic!("expected a deletion, got {reply:?}");
    };
    assert_eq!((group, lines, numbers(&changes)), (1, (35, 37), vec![1]));
    assert!(!blocks_of_main(&protocol)[0].text.contains("fn now"));

    let again = answer(&protocol, serde_json::from_str(&line).unwrap());
    assert_eq!(refusal_of(&again).0, "node_gone");
    undo(&protocol);
    assert_eq!(blocks_of_main(&protocol)[0].text, VERSION_A);
}

#[test]
fn where_no_definition_is_the_reply_says_none() {
    let (protocol, _disk) = protocol_with_version_a();
    let block = block_of_version_a(&protocol);
    let request = Request::DefinitionAt {
        document: "main".to_string(),
        block: 1,
        version: block.version,
        last_change: block.last_change,
        finding: block.finding,
        byte: 0,
    };

    let reply = answer(&protocol, request);

    assert_eq!(json(&reply), r#"{"ok":{"definition":{"found":null}}}"#);
}

#[test]
fn the_files_of_the_repository_are_one_line_of_json() {
    let (protocol, _disk) = protocol_with_version_a();

    let files = answer(&protocol, Request::Files);

    assert_eq!(
        json(&files),
        format!(r#"{{"ok":{{"files":["{A_PATH}"]}}}}"#)
    );
}

#[test]
fn the_nodes_to_add_are_one_line_of_json() {
    let (protocol, _disk) = protocol_with_version_a();
    block_of_version_a(&protocol);
    let request = Request::NodesToAdd {
        document: "main".to_string(),
        file: A_PATH.to_string(),
    };

    let reply = answer(&protocol, request);

    let file_row = r#"{"ok":{"nodes_to_add":[{"node":{"position":0,"version":"5613ed51"#;
    let reply_json = json(&reply);
    assert!(reply_json.starts_with(file_row), "{reply_json}");
    let Reply::Ok(Answer::NodesToAdd(nodes)) = reply else {
        panic!("expected the nodes");
    };
    assert_eq!(
        (nodes[0].kind.as_str(), nodes[0].lines, nodes[0].in_block),
        ("file", (1, 38), Some(1))
    );
    let row = json(&nodes[0]);
    assert!(
        row.contains(r#""kind":"file","lines":[1,38],"first_line":""#),
        "{row}"
    );
    assert!(row.ends_with(r#""in_block":1}"#), "{row}");
}
