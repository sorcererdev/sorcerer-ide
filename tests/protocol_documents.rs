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
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireNode, WirePlace};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use support::{A_PATH, VERSION_A};

fn protocol_with_version_a() -> (Protocol, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let clock = FixedClock::at(std::time::SystemTime::UNIX_EPOCH);
    let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    (Protocol::in_memory(workspace, agents, documents), disk)
}

fn watch(name: &str) -> Request {
    Request::Watch {
        document: name.to_string(),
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
        node: node_at(protocol, position),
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

    let Reply::Ok(Answer::BlockAdded { block }) = add(&protocol, "main", 0, WirePlace::Top) else {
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
fn a_node_that_overlaps_a_block_is_refused_naming_it() {
    let (protocol, _disk) = protocol_with_version_a();
    add(&protocol, "main", 0, WirePlace::Top);

    let reply = add(&protocol, "main", 106, WirePlace::Bottom);

    let (reason, text) = refusal_of(&reply);
    assert_eq!(reason, "block_overlaps");
    assert!(text.contains("block 1"), "{text}");
}

#[test]
fn digits_that_are_not_hex_are_a_bad_node() {
    let (protocol, _disk) = protocol_with_version_a();
    let request = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: WireNode {
            position: 0,
            version: "zzzzzzzz".to_string(),
            hash: "76887934".to_string(),
        },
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
    let (protocol, disk) = protocol_with_version_a();
    add(&protocol, "main", 0, WirePlace::Top);
    disk.delete(A_PATH);

    let Reply::Ok(Answer::Document(document)) = answer(&protocol, watch("main")) else {
        panic!("expected the document");
    };

    let json = serde_json::to_string(&document.blocks[0]).unwrap();
    assert!(json.contains(r#""state":"lost""#), "{json}");
    assert!(!json.contains("reason"), "{json}");
}

#[test]
fn a_block_whose_file_is_not_utf8_reads_unreadable_with_its_reason() {
    let (protocol, disk) = protocol_with_version_a();
    add(&protocol, "main", 0, WirePlace::Top);
    disk.write_bytes(A_PATH, &[0x66, 0xff, 0x0a]);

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

    assert_eq!(json, r#"{"ask":"watch","document":"main"}"#);
}
