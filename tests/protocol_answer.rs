//! `protocol`'s `answer` (§5.6): each request reaches one command or query of `workspace`, and
//! each outcome or refusal comes back as a reply. The workspace is in memory and holds version A.

mod support;

use std::sync::Arc;

use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::{Client, Grant};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireNode, WireSession};
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, MovedClock, NOW_COMMENTED, VERSION_A};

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
    Protocol::in_memory(Arc::new(workspace), Arc::clone(agents))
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
