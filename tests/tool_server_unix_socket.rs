//! `tool_server`'s sessions over the real Unix socket: how lines are cut from the bytes that
//! arrive, how long one may be, and that the core lets a session go before it closes its end.
//! The code is in memory; the sockets are in a temporary folder of each test's own.
//!
//! Not tested here: the bridge over the socket, which copies this process's own standard input
//! and output. `tests/program.rs` runs it as the program.
#![cfg(unix)]

mod support;

use std::io::{self, BufRead, BufReader, Read};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::queries::sessions::sessions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::{Connection, CoreSocket, CoreSockets};
use sorcerer_ide::tool_server::commands::stop_serving::stop_serving;
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, MovedClock, VERSION_A, definitions_nobody_reads, while_serving};
use tempfile::TempDir;

/// The most a message may hold, without its line end: 16 MiB.
const LONGEST_MESSAGE: usize = 16 * 1024 * 1024;

/// A tool server over the real sockets, on version A held in memory.
struct Room {
    server: ToolServer,
    agents: Arc<Agents>,
    sockets: Arc<UnixCoreSockets>,
    _folder: TempDir,
}

fn room() -> Room {
    let folder = TempDir::new().unwrap();
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let agents = Arc::new(Agents::in_memory(Arc::new(MovedClock::at_seconds(1_000))));
    let sockets = Arc::new(UnixCoreSockets::in_folder(
        &folder.path().join("s"),
        folder.path(),
    ));
    let workspace = Arc::new(workspace);
    let definitions = definitions_nobody_reads(&workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let server = ToolServer::real(
        workspace,
        Arc::clone(&agents),
        definitions,
        documents,
        Arc::clone(&sockets) as Arc<dyn CoreSockets>,
    );
    Room {
        server,
        agents,
        sockets,
        _folder: folder,
    }
}

impl Room {
    fn connect(&self) -> Client {
        let connection = self.sockets.connect(CoreSocket::Tools).unwrap();
        Client {
            replies: BufReader::new(Arriving(Arc::clone(&connection))),
            connection,
        }
    }

    /// The numbers of the sessions connected now.
    fn connected(&self) -> Vec<u64> {
        sessions(&self.agents)
            .iter()
            .map(|session| session.number.get())
            .collect()
    }
}

/// A client's end of a connection to the core.
struct Client {
    connection: Arc<dyn Connection>,
    replies: BufReader<Arriving>,
}

impl Client {
    fn send(&self, bytes: &[u8]) {
        self.connection.write_all(bytes).unwrap();
    }

    fn next_reply(&mut self) -> Value {
        let mut line = String::new();
        self.replies.read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'), "not a whole line: {line:?}");
        serde_json::from_str(&line).unwrap()
    }

    /// Everything the core still sends, until it closes its end.
    fn the_rest(&mut self) -> String {
        let mut rest = String::new();
        self.replies.read_to_string(&mut rest).unwrap();
        rest
    }
}

/// What arrives on a connection. A wait of 30 seconds fails the test: no passing test waits so
/// long, and one that waits for ever says nothing.
struct Arriving(Arc<dyn Connection>);

impl Read for Arriving {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0
            .read(buffer, Some(Instant::now() + Duration::from_secs(30)))
    }
}

fn ping(id: u32) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string()
}

fn pong(id: u32) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": {}})
}

/// `ping` with spaces after it, so that it holds `length` bytes in all.
fn padded_ping(length: usize) -> Vec<u8> {
    let mut line = ping(1).into_bytes();
    line.resize(length, b' ');
    line
}

#[test]
fn two_connections_over_the_socket() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut first = room.connect();
        first.send(format!("{}\n", ping(1)).as_bytes());
        assert_eq!(first.next_reply(), pong(1));
        let mut second = room.connect();
        second.send(format!("{}\n", ping(2)).as_bytes());
        assert_eq!(second.next_reply(), pong(2));
        assert_eq!(room.connected(), [1, 2]);

        first.connection.end_writing();
        assert_eq!(first.the_rest(), "");
        assert_eq!(room.connected(), [2]);
    });
}

#[test]
fn stop_ends_an_idle_session_over_the_socket() {
    let room = room();

    while_serving(&room.server, |listening| {
        let mut client = room.connect();
        client.send(format!("{}\n", ping(1)).as_bytes());
        assert_eq!(client.next_reply(), pong(1));

        stop_serving(&room.server, listening);
        assert_eq!(client.the_rest(), "");
        assert!(room.connected().is_empty());
    });
}

#[test]
fn a_reply_being_sent_when_the_core_stops_arrives_whole() {
    let room = room();
    // A reply carries the id it was asked with, so an id of 1 MiB makes a reply too long for the
    // socket to hold: the core is still sending it when its first byte is read.
    let long_id = "x".repeat(1024 * 1024);
    let request = json!({"jsonrpc": "2.0", "id": long_id, "method": "ping"});

    while_serving(&room.server, |listening| {
        let mut client = room.connect();
        client.send(format!("{request}\n").as_bytes());
        let mut first = [0; 1];
        client.replies.read_exact(&mut first).unwrap();
        stop_serving(&room.server, listening);

        let reply = format!("{}{}", char::from(first[0]), client.the_rest());
        let whole = json!({"jsonrpc": "2.0", "id": long_id, "result": {}});
        assert!(reply == format!("{whole}\n"), "{} bytes", reply.len());
        assert!(room.connected().is_empty());
    });
}

#[test]
fn lines_sent_together_are_answered_in_order() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut client = room.connect();
        // The last line has no line end: the end of the input ends it.
        client.send(format!("{}\n{}\n{}", ping(1), ping(2), ping(3)).as_bytes());
        client.connection.end_writing();

        for id in 1..=3 {
            assert_eq!(client.next_reply(), pong(id));
        }
        assert_eq!(client.the_rest(), "");
    });
}

#[test]
fn a_line_that_arrives_in_two_parts_is_one_message() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut client = room.connect();
        let second = format!("{}\n", ping(2));
        let (start, end) = second.split_at(10);
        // The first reply shows that the core has read the start of the second line.
        client.send(format!("{}\n{start}", ping(1)).as_bytes());
        assert_eq!(client.next_reply(), pong(1));
        client.send(end.as_bytes());
        assert_eq!(client.next_reply(), pong(2));
    });
}

#[test]
fn a_line_over_16_mib_ends_the_session() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut client = room.connect();
        client.send(&padded_ping(LONGEST_MESSAGE + 1));

        assert_eq!(
            client.next_reply(),
            json!({"jsonrpc": "2.0", "id": null,
                "error": {"code": -32600, "message": "the message is over 16 MiB"}})
        );
        assert_eq!(client.the_rest(), "");
        assert!(room.connected().is_empty());
    });
}

#[test]
fn a_line_of_16_mib_is_answered() {
    let room = room();

    while_serving(&room.server, |_| {
        let mut client = room.connect();
        client.send(&padded_ping(LONGEST_MESSAGE));
        client.send(b"\n");
        assert_eq!(client.next_reply(), pong(1));
    });
}

#[test]
fn a_line_of_1_mib_is_answered() {
    let room = room();
    let comment = "x".repeat(1024 * 1024);
    let text =
        format!("fn now(&self) -> SystemTime {{\n        // {comment}\n        self.time\n    }}");
    let replace = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "replace_node",
        "arguments": {"file": A_PATH, "node": "106@5613ed51.76887934", "text": text}}});

    let reply = while_serving(&room.server, |_| {
        let mut client = room.connect();
        client.send(format!("{replace}\n").as_bytes());
        client.next_reply()
    });

    assert_eq!(reply["result"]["isError"], json!(false), "{reply}");
    let answer = reply["result"]["content"][0]["text"].as_str().unwrap();
    assert!(answer.starts_with("changed, not saved."), "{answer}");
}
