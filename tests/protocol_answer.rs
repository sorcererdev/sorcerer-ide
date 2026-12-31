//! `protocol`'s `answer` (§5.6): each request reaches one command or query of `workspace`, and
//! each outcome or refusal comes back as a reply. The workspace is in memory and holds version A.

mod support;

use std::sync::Arc;

use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::{Client, Grant};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireBeside, WireEvent, WireNode, WireSession,
};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::{Author, FilePath, TextEdit, TimeOfTheVersion};
use support::{
    A_PATH, AGREE_TEST, CLOCK_A, CLOCK_PATH, MovedClock, NOW_COMMENTED, SYSTEM_CLOCK,
    SYSTEM_CLOCK_PATH, VERSION_A,
};

const NOW_TEXT: &str = "fn now(&self) -> SystemTime {\n        self.time\n    }";

fn protocol_with_version_a() -> Protocol {
    protocol_with_agents(&agents_at_1000())
}

fn agents_at_1000() -> (Arc<Agents>, Arc<MovedClock>) {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    (
        Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<_>)),
        clock,
    )
}

fn protocol_with_agents((agents, _clock): &(Arc<Agents>, Arc<MovedClock>)) -> Protocol {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    protocol_over(workspace, Arc::clone(agents))
}

/// The protocol over `workspace`, with the documents feature built over the same workspace.
fn protocol_over(workspace: Workspace, agents: Arc<Agents>) -> Protocol {
    let workspace = Arc::new(workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let definitions = support::definitions_over(&workspace);
    Protocol::in_memory(workspace, agents, documents, definitions, review, tasks)
}

fn now_node() -> WireNode {
    WireNode {
        position: 106,
        version: "5613ed51".to_string(),
        hash: "76887934".to_string(),
    }
}

fn replace_now() -> Request {
    Request::ReplaceNode {
        file: A_PATH.to_string(),
        node: now_node(),
        text: NOW_COMMENTED.to_string(),
    }
}

fn refusal_reason(reply: &Reply) -> &str {
    match reply {
        Reply::Refused(refusal) => &refusal.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn nodes_reaches_nodes() {
    let protocol = protocol_with_version_a();
    let request = Request::Nodes {
        file: A_PATH.to_string(),
        kind: None,
        lines: None,
    };
    let Reply::Ok(Answer::Nodes(lines)) = answer(&protocol, request) else {
        panic!("expected the nodes");
    };
    assert_eq!(lines.len(), 116);
    assert_eq!(lines[0].node.version.len(), 32);
    assert_eq!(lines[0].node.hash.len(), 32);
}

#[test]
fn read_node_reaches_read_node() {
    let protocol = protocol_with_version_a();
    let request = Request::ReadNode {
        file: A_PATH.to_string(),
        node: now_node(),
    };
    let Reply::Ok(Answer::NodeText(now)) = answer(&protocol, request) else {
        panic!("expected the node's text");
    };
    assert_eq!(now.text, NOW_TEXT);
    assert_eq!(now.lines, (35, 37));
    assert_eq!(now.node.position, 106);
}

#[test]
fn replace_then_save() {
    let protocol = protocol_with_version_a();

    let Reply::Ok(Answer::Replaced { node, events }) = answer(&protocol, replace_now()) else {
        panic!("expected a replace");
    };
    assert_eq!(node.unwrap().text, NOW_COMMENTED);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_changed");
    assert_eq!(events[0].author.as_deref(), Some("person"));

    let save = Request::SaveFile {
        file: Some(A_PATH.to_string()),
    };
    let Reply::Ok(Answer::Saved { events }) = answer(&protocol, save) else {
        panic!("expected a save");
    };
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_saved");
    assert_eq!(events[0].author.as_deref(), Some("person"));

    let Reply::Ok(Answer::Unsaved(files)) = answer(&protocol, Request::UnsavedFiles) else {
        panic!("expected the unsaved files");
    };
    assert!(files.is_empty());
}

#[test]
fn a_changed_node_comes_back_with_its_text() {
    let protocol = protocol_with_version_a();
    assert!(matches!(answer(&protocol, replace_now()), Reply::Ok(_)));

    let reply = answer(&protocol, replace_now());

    assert_eq!(refusal_reason(&reply), "node_changed");
    let Reply::Refused(refusal) = reply else {
        unreachable!()
    };
    assert_eq!(refusal.now.unwrap().text, NOW_COMMENTED);
}

#[test]
fn stop_is_refused_while_unsaved() {
    let protocol = protocol_with_version_a();
    answer(&protocol, replace_now());

    let reply = answer(&protocol, Request::Stop { discard: false });

    assert_eq!(refusal_reason(&reply), "unsaved");
    let Reply::Refused(refusal) = reply else {
        unreachable!()
    };
    assert_eq!(refusal.files, vec![A_PATH.to_string()]);
}

#[test]
fn stop_with_discard_stops() {
    let protocol = protocol_with_version_a();
    answer(&protocol, replace_now());

    let reply = answer(&protocol, Request::Stop { discard: true });

    assert_eq!(reply, Reply::Ok(Answer::Stopped));
    assert!(reply.ends_serving());
}

#[test]
fn a_bad_node_is_refused_by_protocol() {
    let protocol = protocol_with_version_a();
    let request = Request::ReadNode {
        file: A_PATH.to_string(),
        node: WireNode {
            position: 106,
            version: "56".to_string(),
            hash: "76887934".to_string(),
        },
    };

    assert_eq!(refusal_reason(&answer(&protocol, request)), "bad_node");
}

#[test]
fn a_path_outside_the_root_is_the_workspaces_refusal() {
    let protocol = protocol_with_version_a();
    let request = Request::Nodes {
        file: "../x.rs".to_string(),
        kind: None,
        lines: None,
    };

    assert_eq!(
        refusal_reason(&answer(&protocol, request)),
        "path_outside_the_root"
    );
}

#[test]
fn protocol_never_refuses_what_workspace_accepts() {
    let protocol = protocol_with_version_a();
    let session = [
        Request::Nodes {
            file: A_PATH.to_string(),
            kind: Some("function_item".to_string()),
            lines: None,
        },
        Request::ReadNode {
            file: A_PATH.to_string(),
            node: now_node(),
        },
        replace_now(),
        Request::SaveFile {
            file: Some(A_PATH.to_string()),
        },
        Request::UnsavedFiles,
        Request::Stop { discard: false },
    ];

    for request in session {
        let reply = answer(&protocol, request.clone());
        assert!(matches!(reply, Reply::Ok(_)), "{request:?} gave {reply:?}");
    }
}

#[test]
fn messages_round_trip_as_json() {
    let request = Request::ReadNode {
        file: A_PATH.to_string(),
        node: now_node(),
    };
    let json = serde_json::to_string(&request).unwrap();
    assert!(json.contains(r#""ask":"read_node""#), "{json}");
    assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), request);

    let protocol = protocol_with_version_a();
    let reply = answer(
        &protocol,
        Request::ReadNode {
            file: A_PATH.to_string(),
            node: now_node(),
        },
    );
    let json = serde_json::to_value(&reply).unwrap();
    assert!(json["ok"]["node_text"]["text"].is_string(), "{json}");
    assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), reply);
}

#[test]
fn a_replace_after_stop_is_refused_as_closed() {
    let protocol = protocol_with_version_a();
    assert_eq!(
        answer(&protocol, Request::Stop { discard: false }),
        Reply::Ok(Answer::Stopped)
    );

    let reply = answer(&protocol, replace_now());

    assert_eq!(refusal_reason(&reply), "closed");
}

/// The looks come after the answer, on another thread, so a file that cannot be looked at is no refusal.
#[test]
fn look_at_the_disk_is_answered_at_once() {
    let protocol = protocol_with_version_a();

    let reply = answer(&protocol, Request::LookAtTheDisk);

    assert_eq!(reply, Reply::Ok(Answer::Looking));
    let asked = serde_json::to_string(&Request::LookAtTheDisk).unwrap();
    assert_eq!(asked, r#"{"ask":"look_at_the_disk"}"#);
    let answered = serde_json::to_string(&reply).unwrap();
    assert_eq!(answered, r#"{"ok":"looking"}"#);
}

#[test]
fn open_notes_is_answered_with_the_file() {
    let protocol = protocol_with_version_a();

    let reply = answer(&protocol, Request::OpenNotes);

    let file = ".sorcerer-ide/notes.md".to_string();
    assert_eq!(reply, Reply::Ok(Answer::NotesOpen { file }));
    let asked = serde_json::to_string(&Request::OpenNotes).unwrap();
    assert_eq!(asked, r#"{"ask":"open_notes"}"#);
}

#[test]
fn sessions_with_none_one_and_two() {
    let held = agents_at_1000();
    let (agents, clock) = &held;
    let protocol = protocol_with_agents(&held);
    let asks = || answer(&protocol, Request::Sessions);
    assert_eq!(asks(), Reply::Ok(Answer::Sessions(vec![])));

    let first = open_session(
        agents,
        &OpenSessionRequest {
            may_call: Grant::of(["nodes"]),
        },
    );
    let client = Client::cleaned("claude-code", "2.1.337");
    name_client(
        agents,
        &NameClientRequest {
            session: first,
            client,
        },
    );
    clock.forward(185);
    let one = WireSession {
        number: 1,
        client: Some("claude-code 2.1.337".to_string()),
        connected_seconds: 185,
    };
    assert_eq!(asks(), Reply::Ok(Answer::Sessions(vec![one.clone()])));

    open_session(
        agents,
        &OpenSessionRequest {
            may_call: Grant::of([]),
        },
    );
    clock.forward(20);
    let two = WireSession {
        number: 2,
        client: None,
        connected_seconds: 20,
    };
    let one_later = WireSession {
        connected_seconds: 205,
        ..one
    };
    assert_eq!(asks(), Reply::Ok(Answer::Sessions(vec![one_later, two])));
}

#[test]
fn the_sessions_request_is_written_as_json() {
    let json = serde_json::to_string(&Request::Sessions).unwrap();
    assert_eq!(json, r#"{"ask":"sessions"}"#);
}

#[test]
fn a_client_that_cleaning_leaves_empty_is_no_client() {
    let held = agents_at_1000();
    let (agents, _clock) = &held;
    let protocol = protocol_with_agents(&held);
    let session = open_session(
        agents,
        &OpenSessionRequest {
            may_call: Grant::of([]),
        },
    );
    let client = Client::cleaned("\u{1b}", "\u{1b}");
    name_client(agents, &NameClientRequest { session, client });

    let Reply::Ok(Answer::Sessions(sessions)) = answer(&protocol, Request::Sessions) else {
        panic!("expected the sessions");
    };

    assert_eq!(sessions[0].client, None);
}

fn protocol_with_the_clock_test() -> Protocol {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(CLOCK_PATH, CLOCK_A);
    protocol_over(workspace, agents_at_1000().0)
}

fn clock_node(position: u32, version: &str, hash: &str) -> WireNode {
    WireNode {
        position,
        version: version.to_string(),
        hash: hash.to_string(),
    }
}

/// The second test of `tests/clock.rs`.
fn second_test() -> WireNode {
    clock_node(113, "f5742195", "5ba67b5e")
}

fn insert_agree_test(beside: WireBeside) -> Request {
    Request::InsertNode {
        file: CLOCK_PATH.to_string(),
        beside,
        text: AGREE_TEST.to_string(),
    }
}

#[test]
fn insert_node_reaches_insert_node() {
    let protocol = protocol_with_the_clock_test();

    let request = insert_agree_test(WireBeside::After(second_test()));
    let Reply::Ok(Answer::Inserted {
        lines,
        text,
        nodes,
        events,
    }) = answer(&protocol, request)
    else {
        panic!("expected an insert");
    };

    assert_eq!(lines, (37, 43));
    assert_eq!(text, AGREE_TEST);
    let kinds: Vec<(&str, (usize, usize))> = nodes
        .iter()
        .map(|line| (line.kind.as_str(), line.lines))
        .collect();
    assert_eq!(
        kinds,
        [("attribute_item", (37, 37)), ("function_item", (38, 43))]
    );
    assert_eq!(nodes[0].node.version.len(), 32);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_changed");
    assert_eq!(events[0].author.as_deref(), Some("person"));

    let save = Request::SaveFile {
        file: Some(CLOCK_PATH.to_string()),
    };
    assert!(matches!(answer(&protocol, save), Reply::Ok(_)));
    let Reply::Ok(Answer::Nodes(listed)) = answer(
        &protocol,
        Request::Nodes {
            file: CLOCK_PATH.to_string(),
            kind: None,
            lines: Some((37, 37)),
        },
    ) else {
        panic!("expected the nodes");
    };
    let line_37 = listed.iter().find(|line| line.lines == (37, 37)).unwrap();
    assert_eq!(line_37.first_line, "#[test]");
}

#[test]
fn create_file_reaches_create_file() {
    let protocol = protocol_with_the_clock_test();

    let request = Request::CreateFile {
        file: SYSTEM_CLOCK_PATH.to_string(),
        text: SYSTEM_CLOCK.to_string(),
    };
    let Reply::Ok(Answer::Created { file, events }) = answer(&protocol, request) else {
        panic!("expected a create");
    };

    assert_eq!(file.node.position, 0);
    assert_eq!(file.node.version.len(), 32);
    assert!(file.node.version.starts_with("6c751d0e"));
    assert!(file.node.hash.starts_with("4671137c"));
    assert_eq!(file.lines, (1, 16));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_created");
    assert_eq!(events[0].file, SYSTEM_CLOCK_PATH);
    assert_eq!(events[0].author.as_deref(), Some("person"));

    let save = Request::SaveFile {
        file: Some(SYSTEM_CLOCK_PATH.to_string()),
    };
    let Reply::Ok(Answer::Saved { events }) = answer(&protocol, save) else {
        panic!("expected a save");
    };
    assert_eq!(events[0].what, "file_saved");
    assert_eq!(events[0].file, SYSTEM_CLOCK_PATH);
}

#[test]
fn the_three_new_refusals() {
    let protocol = protocol_with_the_clock_test();

    let create_there = Request::CreateFile {
        file: CLOCK_PATH.to_string(),
        text: String::new(),
    };
    let shares_a_line = insert_agree_test(WireBeside::After(id_of(&protocol, 61)));
    let beside_the_root = insert_agree_test(WireBeside::Before(id_of(&protocol, 0)));
    let table = [
        (
            create_there,
            "already_there",
            "there is already a file at tests/clock.rs.",
        ),
        (
            shares_a_line,
            "shares_a_line",
            "the node shares its line with other code. Replace the node around it, \
             59@f5742195.64daec3f, instead.",
        ),
        (
            beside_the_root,
            "nothing_beside_the_root",
            "nothing can be put beside a file's root, or deleted in its place. Give a node inside \
             it; to change the whole file, replace the file's own node; to delete the file, use \
             `delete-file`.",
        ),
    ];

    for (request, reason, text) in table {
        let Reply::Refused(refusal) = answer(&protocol, request) else {
            panic!("expected a refusal for {reason}");
        };
        assert_eq!(
            (refusal.reason.as_str(), refusal.text.as_str()),
            (reason, text)
        );
    }
}

/// The id of a node of `tests/clock.rs`, asked of the workspace so the test copies no hash.
fn id_of(protocol: &Protocol, position: u32) -> WireNode {
    let Reply::Ok(Answer::Nodes(listed)) = answer(
        protocol,
        Request::Nodes {
            file: CLOCK_PATH.to_string(),
            kind: None,
            lines: None,
        },
    ) else {
        panic!("expected the nodes");
    };
    listed
        .into_iter()
        .find(|line| line.node.position == position)
        .unwrap()
        .node
}

#[test]
fn the_new_requests_and_a_place_round_trip_as_json() {
    let insert = insert_agree_test(WireBeside::After(second_test()));
    let json = serde_json::to_string(&insert).unwrap();
    assert!(json.contains(r#""ask":"insert_node""#), "{json}");
    assert!(
        json.contains(r#""beside":{"after":{"position":113,"#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), insert);

    let create = Request::CreateFile {
        file: SYSTEM_CLOCK_PATH.to_string(),
        text: SYSTEM_CLOCK.to_string(),
    };
    let json = serde_json::to_string(&create).unwrap();
    assert!(json.contains(r#""ask":"create_file""#), "{json}");
    assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), create);

    let before = WireBeside::Before(second_test());
    let json = serde_json::to_string(&before).unwrap();
    assert!(json.starts_with(r#"{"before":{"#), "{json}");
    assert_eq!(serde_json::from_str::<WireBeside>(&json).unwrap(), before);
}

#[test]
fn a_bad_node_in_beside_is_refused_by_protocol() {
    let protocol = protocol_with_the_clock_test();

    for beside in [
        WireBeside::Before(clock_node(113, "f5", "5ba67b5e")),
        WireBeside::After(clock_node(113, "f5742195", "zz")),
    ] {
        let reply = answer(&protocol, insert_agree_test(beside));

        assert_eq!(refusal_reason(&reply), "bad_node");
    }
}

const FIXED_CLOCK_PATH: &str = "tests/fixed_clock.rs";

/// Like `protocol_with_the_clock_test`, with the disk kept so that a test can look at it.
fn protocol_with_the_clock_test_and_its_disk() -> (Protocol, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(CLOCK_PATH, CLOCK_A);
    (protocol_over(workspace, agents_at_1000().0), disk)
}

/// The third test of `tests/clock.rs`.
fn third_test(protocol: &Protocol) -> WireNode {
    id_of(protocol, 188)
}

#[test]
fn delete_node_reaches_delete_node() {
    let protocol = protocol_with_the_clock_test();
    let request = Request::DeleteNode {
        file: CLOCK_PATH.to_string(),
        node: third_test(&protocol),
    };

    let Reply::Ok(Answer::Deleted {
        lines,
        text,
        events,
    }) = answer(&protocol, request)
    else {
        panic!("expected a delete");
    };

    assert_eq!(lines, (37, 42));
    assert!(
        text.starts_with(
            "#[test]\nfn the_system_clock_gives_a_time_after_this_code_was_written() {\n"
        ),
        "{text}"
    );
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_changed");
    assert_eq!(events[0].file, CLOCK_PATH);
    assert_eq!(events[0].author.as_deref(), Some("person"));
    let Reply::Ok(Answer::Unsaved(files)) = answer(&protocol, Request::UnsavedFiles) else {
        panic!("expected the unsaved files");
    };
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file, CLOCK_PATH);
}

#[test]
fn delete_file_reaches_delete_file() {
    let (protocol, disk) = protocol_with_the_clock_test_and_its_disk();
    let request = Request::DeleteFile {
        file: CLOCK_PATH.to_string(),
        node: id_of(&protocol, 0),
    };

    let Reply::Ok(Answer::FileDeleted { events }) = answer(&protocol, request) else {
        panic!("expected a delete of the file");
    };

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].what, "file_deleted");
    assert_eq!(events[0].file, CLOCK_PATH);
    assert!(events[0].old.as_deref().unwrap().starts_with("f5742195"));
    assert_eq!(events[0].author.as_deref(), Some("person"));
    assert_eq!(disk.read(CLOCK_PATH), None);
}

#[test]
fn rename_file_reaches_rename_file() {
    let (protocol, disk) = protocol_with_the_clock_test_and_its_disk();
    let request = Request::RenameFile {
        file: CLOCK_PATH.to_string(),
        to: FIXED_CLOCK_PATH.to_string(),
    };

    let Reply::Ok(Answer::Renamed { events }) = answer(&protocol, request) else {
        panic!("expected a rename");
    };

    assert_eq!(
        events,
        [WireEvent {
            what: "file_renamed".to_string(),
            file: CLOCK_PATH.to_string(),
            old: None,
            new: None,
            to: Some(FIXED_CLOCK_PATH.to_string()),
            author: Some("person".to_string()),
        }]
    );
    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(disk.read(FIXED_CLOCK_PATH).as_deref(), Some(CLOCK_A));
}

#[test]
fn a_node_inside_the_file_is_refused_with_its_words() {
    let protocol = protocol_with_the_clock_test();
    let request = Request::DeleteFile {
        file: CLOCK_PATH.to_string(),
        node: third_test(&protocol),
    };

    let Reply::Refused(refusal) = answer(&protocol, request) else {
        panic!("expected a refusal");
    };

    assert_eq!(refusal.reason, "node_inside_the_file");
    assert_eq!(
        refusal.text,
        "the node is inside tests/clock.rs. To delete the node, use `delete`; to delete the \
         file, give its own node, which `nodes tests/clock.rs --kind file` lists."
    );
}

#[test]
fn the_delete_and_rename_requests_and_a_rename_event_round_trip_as_json() {
    let node = second_test();
    let requests = [
        (
            Request::DeleteNode {
                file: CLOCK_PATH.to_string(),
                node: node.clone(),
            },
            "delete_node",
        ),
        (
            Request::DeleteFile {
                file: CLOCK_PATH.to_string(),
                node,
            },
            "delete_file",
        ),
        (
            Request::RenameFile {
                file: CLOCK_PATH.to_string(),
                to: FIXED_CLOCK_PATH.to_string(),
            },
            "rename_file",
        ),
    ];
    for (request, ask) in requests {
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains(&format!(r#""ask":"{ask}""#)), "{json}");
        assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), request);
    }

    let renamed = Reply::Ok(Answer::Renamed {
        events: vec![WireEvent {
            what: "file_renamed".to_string(),
            file: CLOCK_PATH.to_string(),
            old: None,
            new: None,
            to: Some(FIXED_CLOCK_PATH.to_string()),
            author: Some("person".to_string()),
        }],
    });
    let json = serde_json::to_value(&renamed).unwrap();
    assert_eq!(json["ok"]["renamed"]["events"][0]["to"], FIXED_CLOCK_PATH);
    assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), renamed);

    let deleted = Reply::Ok(Answer::Deleted {
        lines: (37, 42),
        text: "fn a() {}".to_string(),
        events: vec![],
    });
    let json = serde_json::to_value(&deleted).unwrap();
    assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), deleted);
    let file_deleted = Reply::Ok(Answer::FileDeleted { events: vec![] });
    let json = serde_json::to_value(&file_deleted).unwrap();
    assert!(json["ok"]["file_deleted"].is_object(), "{json}");
    assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), file_deleted);
}

#[test]
fn a_bad_node_in_a_delete_is_refused_by_protocol() {
    let protocol = protocol_with_the_clock_test();

    for node in [
        clock_node(188, "f5", "88cb94e6"),
        clock_node(188, "f5742195", "zz"),
    ] {
        for request in [
            Request::DeleteNode {
                file: CLOCK_PATH.to_string(),
                node: node.clone(),
            },
            Request::DeleteFile {
                file: CLOCK_PATH.to_string(),
                node: node.clone(),
            },
        ] {
            let reply = answer(&protocol, request);

            assert_eq!(refusal_reason(&reply), "bad_node");
        }
    }
}

#[test]
fn yaml_that_would_land_elsewhere_is_refused_with_its_words() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(
        "a.yaml",
        "jobs:\n  build:\n    steps:\n      - name: b\n  test: 1\n",
    );
    let protocol = protocol_over(workspace, agents_at_1000().0);
    let Reply::Ok(Answer::Nodes(listed)) = answer(
        &protocol,
        Request::Nodes {
            file: "a.yaml".to_string(),
            kind: Some("block_sequence_item".to_string()),
            lines: None,
        },
    ) else {
        panic!("expected the nodes");
    };

    let Reply::Refused(refusal) = answer(
        &protocol,
        Request::ReplaceNode {
            file: "a.yaml".to_string(),
            node: listed[0].node.clone(),
            text: "- name: b\n  run: z".to_string(),
        },
    ) else {
        panic!("expected a refusal");
    };

    assert_eq!(refusal.reason, "lands_elsewhere");
    assert_eq!(
        refusal.text,
        "part of the text would land outside the place you gave: in this file the indent of a line \
         says what it is part of. The first line starts at column 7; give every later line the \
         indent it is to have in the file. If a line belongs where it would land, replace a \
         node around the place instead. If the first line itself belongs elsewhere, \
         put the text beside a node that it is to stand with."
    );
}

/// A script in a YAML file, and a comment indented as the script is: taken out, the comment
/// beside it would turn into a line of the script.
const YAML_SCRIPT: &str = "a:\n  run: |\n    echo a\n# off\n    # X: 1\nb: 1\n";

#[test]
fn a_yaml_edit_that_changes_a_node_beside_it_is_refused_with_its_words() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("a.yaml", YAML_SCRIPT);
    let protocol = protocol_over(workspace, agents_at_1000().0);
    let Reply::Ok(Answer::Nodes(listed)) = answer(
        &protocol,
        Request::Nodes {
            file: "a.yaml".to_string(),
            kind: Some("comment".to_string()),
            lines: None,
        },
    ) else {
        panic!("expected the nodes");
    };
    let off = listed
        .iter()
        .find(|line| line.first_line == "# off")
        .unwrap();

    let Reply::Refused(refusal) = answer(
        &protocol,
        Request::DeleteNode {
            file: "a.yaml".to_string(),
            node: off.node.clone(),
        },
    ) else {
        panic!("expected a refusal");
    };

    assert_eq!(refusal.reason, "changes_a_node_beside");
    assert!(
        refusal
            .text
            .starts_with("the change would make a line beside it part of another node, "),
        "{}",
        refusal.text
    );
    assert!(
        refusal
            .text
            .ends_with(", and change its value. Replace a node around both instead."),
        "{}",
        refusal.text
    );
}

#[test]
fn a_file_that_does_not_parse_as_typed_is_refused_with_who_typed_last() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let bracket = TextEdit {
        file: FilePath::new(A_PATH).unwrap(),
        version: HexStart::parse("5613ed51").unwrap(),
        range: 1037..1037,
        time: TimeOfTheVersion::Latest,
        text: "(".to_string(),
    };
    let request = EditTextRequest {
        edits: vec![bracket],
        author: Author::Person,
    };
    edit_text(&workspace, &request).unwrap();
    let (agents, _clock) = agents_at_1000();
    let protocol = protocol_over(workspace, agents);

    let Reply::Refused(refusal) = answer(&protocol, replace_now()) else {
        panic!("expected a refusal");
    };

    assert_eq!(refusal.reason, "not_parsing");
    assert_eq!(
        refusal.text,
        "src/platform/adapters/fixed_clock.rs does not parse as it stands; person changed it last."
    );
}
