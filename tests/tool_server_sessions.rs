//! `tool_server`'s sessions over the in-memory link: a connection is a session, from its opening
//! to its end, whichever way it ends. And how a refusal of the core's sockets reaches the caller,
//! with a double that refuses.

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sorcerer_ide::agents::commands::expect_no_more::expect_no_more;
use sorcerer_ide::agents::commands::expect_session::expect_session;
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::queries::name_of_session::name_of_session;
use sorcerer_ide::agents::queries::session_of_ticket::session_of_ticket;
use sorcerer_ide::agents::queries::sessions::sessions;
use sorcerer_ide::platform::adapters::refused_core_sockets::RefusedCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::CoreSocketsError;
use sorcerer_ide::tool_server::commands::bridge::bridge;
use sorcerer_ide::tool_server::commands::listen_for_sessions::listen_for_sessions;
use sorcerer_ide::tool_server::commands::serve_tools::serve_tools;
use sorcerer_ide::tool_server::commands::stop_serving::stop_serving;
use sorcerer_ide::tool_server::main::{TestSession, TestSessions, ToolServer};
use sorcerer_ide::tool_server::{BridgeEnd, ToolsLinkError};
use sorcerer_ide::workspace::SessionNumber;
use sorcerer_ide::workspace::main::Workspace;
use support::{MovedClock, definitions_nobody_reads, while_serving};

const BAD_PATH: &str = "bad.rs";

/// A tool server in memory, the agents it opens sessions in, and its clients' ends.
struct Room {
    server: ToolServer,
    agents: Arc<Agents>,
    clients: TestSessions,
}

/// A room whose disk holds one file, `bad.rs`, and a panic for whoever reads it.
fn room() -> Room {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(BAD_PATH, "fn bad() {}\n");
    disk.panic_when_read(BAD_PATH);
    let agents = agents();
    let workspace = Arc::new(workspace);
    let definitions = definitions_nobody_reads(&workspace);
    let (server, clients) =
        ToolServer::in_memory_with_sessions(workspace, Arc::clone(&agents), definitions);
    Room {
        server,
        agents,
        clients,
    }
}

fn agents() -> Arc<Agents> {
    Arc::new(Agents::in_memory(Arc::new(MovedClock::at_seconds(1_000))))
}

impl Room {
    /// The numbers of the sessions connected now.
    fn connected(&self) -> Vec<u64> {
        sessions(&self.agents)
            .iter()
            .map(|session| session.number.get())
            .collect()
    }

    /// Waits until the sessions connected are `numbers`; fails the test after 30 seconds, which no
    /// passing test comes near.
    fn wait_until_connected(&self, numbers: &[u64]) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.connected() != numbers {
            assert!(
                Instant::now() < deadline,
                "waited 30 seconds for the sessions {numbers:?}, and they are {:?}",
                self.connected()
            );
            std::thread::yield_now();
        }
    }

    /// A client that has sent one `ping` and had its answer, so its session is open.
    fn connected_client(&self) -> TestSession {
        let client = self.clients.connect();
        client.send(&ping(1));
        assert_eq!(client.next_reply(), Some(pong(1)));
        client
    }
}

fn ping(id: u32) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string()
}

fn pong(id: u32) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string()
}

fn call_nodes(file: &str) -> String {
    json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "nodes", "arguments": {"file": file}}})
    .to_string()
}

/// The line by which a program that the core started shows its ticket.
fn claim(ticket: &str) -> String {
    json!({"jsonrpc": "2.0", "method": "sorcerer/claim", "params": {"ticket": ticket}}).to_string()
}

#[test]
fn two_connections_are_two_sessions() {
    let room = room();

    let connected = while_serving(&room.server, |_| {
        let _first = room.connected_client();
        let _second = room.connected_client();
        room.connected()
    });

    assert_eq!(connected, [1, 2]);
}

#[test]
fn closing_one_ends_that_session() {
    let room = room();

    let connected = while_serving(&room.server, |_| {
        let first = room.connected_client();
        let _second = room.connected_client();
        first.end();
        room.connected()
    });

    assert_eq!(connected, [2]);
}

#[test]
fn a_session_may_call_all_ten_tools() {
    let room = room();

    let listed = while_serving(&room.server, |_| {
        let client = room.clients.connect();
        client.send(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        client.next_reply().unwrap()
    });

    let listed: Value = serde_json::from_str(&listed).unwrap();
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "find",
            "search",
            "nodes",
            "read_node",
            "replace_node",
            "insert_node",
            "delete_node",
            "create_file",
            "delete_file",
            "rename_file",
            "save_file",
            "unsaved_files",
        ]
    );
}

#[test]
fn a_client_that_goes_without_ending_its_lines_ends_its_session() {
    let room = room();

    while_serving(&room.server, |_| {
        let first = room.connected_client();
        let _second = room.connected_client();
        drop(first);
        room.wait_until_connected(&[2]);
    });
}

#[test]
fn a_reply_that_reaches_nobody_ends_the_session() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut first = room.connected_client();
        let _second = room.connected_client();
        first.stop_reading();
        first.send(&ping(2));
        // The first client could still send, so only the lost reply ends its session.
        room.wait_until_connected(&[2]);
    });
}

#[test]
fn stop_ends_an_idle_session() {
    let room = room();

    while_serving(&room.server, |listening| {
        let client = room.connected_client();
        stop_serving(&room.server, listening);
        assert_eq!(client.next_reply(), None);
        assert!(room.connected().is_empty());
    });
}

#[test]
fn stop_ends_a_session_that_has_sent_nothing() {
    let room = room();

    while_serving(&room.server, |listening| {
        let client = room.clients.connect();
        // The session is open once it is listed, and has had no line to answer.
        room.wait_until_connected(&[1]);
        stop_serving(&room.server, listening);
        assert_eq!(client.next_reply(), None);
        assert!(room.connected().is_empty());
    });
}

#[test]
fn stop_before_serving_leaves_nobody_waiting() {
    let room = room();
    let listening = listen_for_sessions(&room.server).unwrap();
    let waiting = room.clients.connect();
    waiting.send(&ping(1));

    stop_serving(&room.server, &listening);

    assert_eq!(waiting.next_reply(), None);
    assert_eq!(room.clients.connect().next_reply(), None);
    assert_eq!(serve_tools(&room.server, &listening), Ok(()));
    assert!(room.connected().is_empty());
}

#[test]
fn a_panic_ends_one_session() {
    let room = room();

    // The panic's message on standard error is expected: it is the fault this test plays.
    while_serving(&room.server, |_| {
        let faulty = room.connected_client();
        let other = room.connected_client();
        faulty.send(&call_nodes(BAD_PATH));
        assert_eq!(faulty.next_reply(), None);
        assert_eq!(room.connected(), [2]);

        other.send(&ping(3));
        assert_eq!(other.next_reply(), Some(pong(3)));
        let _new = room.connected_client();
        assert_eq!(room.connected(), [2, 3]);
    });

    assert!(room.connected().is_empty());
}

#[test]
fn the_bridge_gives_every_reply_before_it_ends() {
    let room = room();
    room.clients
        .run_bridge_with(&[&ping(1), &ping(2), &ping(3)]);

    let ended = while_serving(&room.server, |_| bridge(&room.server, None));

    assert_eq!(ended, Ok(BridgeEnd::InputEnded));
    assert_eq!(room.clients.bridge_output(), [pong(1), pong(2), pong(3)]);
}

#[test]
fn a_core_listens_once_at_a_time_in_memory() {
    let room = room();
    assert_eq!(bridge(&room.server, None), Err(ToolsLinkError::NoCore));

    let listening = listen_for_sessions(&room.server).unwrap();
    assert_eq!(
        listen_for_sessions(&room.server).err(),
        Some(ToolsLinkError::AlreadyServing)
    );

    drop(listening);
    assert_eq!(bridge(&room.server, None), Err(ToolsLinkError::NoCore));
    assert!(listen_for_sessions(&room.server).is_ok());
}

#[test]
fn a_refusal_of_the_sockets_reaches_the_caller() {
    let refusals = [
        (CoreSocketsError::NoCore, ToolsLinkError::NoCore),
        (
            CoreSocketsError::AlreadyServing,
            ToolsLinkError::AlreadyServing,
        ),
        (
            CoreSocketsError::NotOnThisSystem,
            ToolsLinkError::NotOnThisSystem,
        ),
        (
            CoreSocketsError::Broken("no room".to_string()),
            ToolsLinkError::Broken("no room".to_string()),
        ),
    ];
    for (refusal, expected) in refusals {
        let (workspace, _disk) = Workspace::in_memory();
        let sockets = Arc::new(RefusedCoreSockets::with(refusal));
        let workspace = Arc::new(workspace);
        let definitions = definitions_nobody_reads(&workspace);
        let server = ToolServer::real(workspace, agents(), definitions, sockets);

        assert_eq!(listen_for_sessions(&server).err(), Some(expected.clone()));
        assert_eq!(bridge(&server, None), Err(expected));
    }
}

#[test]
fn a_wrong_ticket_ends_the_connection() {
    let room = room();
    let used = expect_session(&room.agents, "task 1");
    let withdrawn = expect_session(&room.agents, "task 2");
    expect_no_more(&room.agents, &withdrawn);

    while_serving(&room.server, |_| {
        let of_the_task = room.clients.connect();
        of_the_task.send(&claim(used.digits()));
        of_the_task.send(&ping(1));
        assert_eq!(of_the_task.next_reply(), Some(pong(1)));

        let made_up = "f".repeat(32);
        for shown in [used.digits(), withdrawn.digits(), &made_up, "2", ""] {
            let client = room.clients.connect();
            client.send(&claim(shown));
            client.send(&ping(1));
            assert_eq!(client.next_reply(), None, "after showing {shown:?}");
        }
        room.wait_until_connected(&[1]);
    });
}

#[test]
fn a_claim_on_the_second_line_does_nothing() {
    let room = room();
    let ticket = expect_session(&room.agents, "task 1");

    while_serving(&room.server, |_| {
        let client = room.connected_client();
        client.send(&claim(ticket.digits()));
        client.send(&ping(2));
        assert_eq!(client.next_reply(), Some(pong(2)));
        assert_eq!(session_of_ticket(&room.agents, &ticket), None);
        assert_eq!(name_of_session(&room.agents, SessionNumber::FIRST), None);
    });
}

#[test]
fn the_bridge_claims_before_its_input() {
    let room = room();
    let ticket = expect_session(&room.agents, "task 2  make now monotonic");
    let initialize = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "claude-code", "version": "2.1"}}})
    .to_string();
    room.clients
        .run_bridge_with(&[&initialize, &ping(1), &ping(2), &ping(3)]);

    let ended = while_serving(&room.server, |_| bridge(&room.server, Some(&ticket)));

    assert_eq!(ended, Ok(BridgeEnd::InputEnded));
    let replies = room.clients.bridge_output();
    assert!(replies[0].contains("protocolVersion"), "{replies:?}");
    assert_eq!(replies[1..], [pong(1), pong(2), pong(3)]);
    let session = session_of_ticket(&room.agents, &ticket).unwrap();
    assert_eq!(
        name_of_session(&room.agents, session).as_deref(),
        Some("task 2  make now monotonic")
    );
}

/// Its input is still open, so it was the core that ended the bridge.
#[test]
fn an_agent_whose_ticket_is_refused_is_asked_to_end() {
    let room = room();
    let ticket = expect_session(&room.agents, "task 1");
    expect_no_more(&room.agents, &ticket);
    room.clients.run_bridge_left_open_with(&[&ping(1)]);

    let ended = while_serving(&room.server, |_| bridge(&room.server, Some(&ticket)));

    assert_eq!(ended, Ok(BridgeEnd::CoreClosed));
    assert_eq!(room.clients.bridge_output(), [""; 0]);
    assert_eq!(room.clients.times_the_agent_was_asked_to_end(), 1);
}

#[test]
fn an_agent_with_a_ticket_and_no_core_is_asked_to_end() {
    let room = room();
    let ticket = expect_session(&room.agents, "task 1");

    let ended = bridge(&room.server, Some(&ticket));

    assert_eq!(ended, Err(ToolsLinkError::NoCore));
    assert_eq!(room.clients.times_the_agent_was_asked_to_end(), 1);
}

#[test]
fn an_agent_that_ends_by_itself_is_not_asked_to() {
    let room = room();
    let ticket = expect_session(&room.agents, "task 1");
    room.clients.run_bridge_with(&[&ping(1)]);

    let ended = while_serving(&room.server, |_| bridge(&room.server, Some(&ticket)));

    assert_eq!(ended, Ok(BridgeEnd::InputEnded));
    assert_eq!(room.clients.times_the_agent_was_asked_to_end(), 0);
}

/// Without a ticket the bridge was started by the person's own `claude`, which goes on without the core.
#[test]
fn an_agent_of_the_person_is_never_asked_to_end() {
    let room = room();
    assert_eq!(bridge(&room.server, None), Err(ToolsLinkError::NoCore));

    // A line that is too long ends the session.
    let too_long = "x".repeat(16 * 1024 * 1024 + 1);
    room.clients.run_bridge_left_open_with(&[&too_long]);
    let ended = while_serving(&room.server, |_| bridge(&room.server, None));

    assert_eq!(ended, Ok(BridgeEnd::CoreClosed));
    assert_eq!(room.clients.times_the_agent_was_asked_to_end(), 0);
}
