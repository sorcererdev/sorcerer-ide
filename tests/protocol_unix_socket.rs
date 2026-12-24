//! `protocol` over the real Unix socket (§5.6): one JSON object per line, one connection per
//! request. Each test has its own temporary folder, which holds both the repository and the
//! socket's folder, so nothing is written outside it.
//!
//! Not tested: a socket folder owned by another user. Making one needs a second user or root. What
//! the proof of ownership rests on without one is tested: the socket is only the user's, a lock
//! file that is a link is refused, and the probe file the proof makes is not left behind.
#![cfg(unix)]

mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Answer, LinkError, Reply, Request, WireNode};
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, NOW_COMMENTED, VERSION_A};
use tempfile::TempDir;

const NOW_TEXT: &str = "fn now(&self) -> SystemTime {\n        self.time\n    }";

/// The most a request line may hold: 16 MiB.
const LONGEST_REQUEST: usize = 16 * 1024 * 1024;

/// A temporary repository: a `.git` folder and version A at its path.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    let file = dir.path().join(A_PATH);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, VERSION_A).unwrap();
    dir
}

/// The socket's folder of a test: `s` in its temporary folder, short enough for a socket path.
fn sockets(dir: &TempDir) -> PathBuf {
    dir.path().join("s")
}

fn protocol_on(dir: &TempDir) -> Protocol {
    protocol_with_sockets_in(dir, &sockets(dir))
}

fn protocol_with_sockets_in(dir: &TempDir, folder: &Path) -> Protocol {
    let root = dir.path();
    let workspace = Arc::new(Workspace::real(root.to_path_buf()));
    Protocol::real_with_socket_folder(workspace, root, folder)
}

fn socket_of(dir: &TempDir) -> PathBuf {
    Protocol::socket_path_in(&sockets(dir), dir.path())
}

fn now_node() -> WireNode {
    WireNode {
        position: 106,
        version: "5613ed51".to_string(),
        hash: "76887934".to_string(),
    }
}

fn read_now() -> Request {
    Request::ReadNode {
        file: A_PATH.to_string(),
        node: now_node(),
    }
}

fn replace_now(text: &str) -> Request {
    Request::ReplaceNode {
        file: A_PATH.to_string(),
        node: now_node(),
        text: text.to_string(),
    }
}

/// Sends `request` once the core in another thread has bound its socket: until then `send`
/// gives `NoCore`, so it is tried again, at most 100,000 times, yielding between tries.
fn send_once_serving(protocol: &Protocol, request: &Request) -> Result<Reply, LinkError> {
    for _ in 0..100_000 {
        match send(protocol, request) {
            Err(LinkError::NoCore) => std::thread::yield_now(),
            outcome => return outcome,
        }
    }
    Err(LinkError::NoCore)
}

/// What one run of a core gave: what the test did while it served, the reply to the `stop` that
/// ended it, and what `serve` returned.
struct Run<T> {
    outcome: T,
    stopped: Result<Reply, LinkError>,
    served: Result<(), LinkError>,
}

impl<T> Run<T> {
    /// The outcome, once the core is known to have stopped cleanly.
    fn stopped_cleanly(self) -> T {
        assert_eq!(self.stopped, Ok(Reply::Ok(Answer::Stopped)));
        assert_eq!(self.served, Ok(()));
        self.outcome
    }
}

/// Runs `while_serving` with a core serving `protocol` in another thread, then stops the core
/// (discarding unsaved edits). Nothing is asserted while the core serves: a failed assertion
/// there would leave the core running and the test waiting on it for ever.
fn with_a_core<T: Send>(protocol: &Protocol, while_serving: impl FnOnce() -> T + Send) -> Run<T> {
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(protocol));
        let outcome = while_serving();
        let stopped = send_once_serving(protocol, &Request::Stop { discard: true });
        Run {
            outcome,
            stopped,
            served: serving.join().unwrap(),
        }
    })
}

fn node_text(reply: &Result<Reply, LinkError>) -> &str {
    match reply {
        Ok(Reply::Ok(Answer::NodeText(now))) => &now.text,
        other => panic!("expected a node's text, got {other:?}"),
    }
}

fn is_unsaved_list(reply: &Result<Reply, LinkError>) -> bool {
    matches!(reply, Ok(Reply::Ok(Answer::Unsaved(_))))
}

#[test]
fn read_over_the_socket() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let read =
        with_a_core(&protocol, || send_once_serving(&protocol, &read_now())).stopped_cleanly();

    assert_eq!(node_text(&read), NOW_TEXT);
    let Ok(Reply::Ok(Answer::NodeText(now))) = read else {
        unreachable!()
    };
    assert_eq!(now.lines, (35, 37));
    assert!(!socket_of(&dir).exists());
}

/// All the nodes of the file: a reply of several 8 KB reads.
fn all_nodes() -> Request {
    Request::Nodes {
        file: A_PATH.to_string(),
        kind: None,
        lines: None,
    }
}

#[test]
fn every_reply_longer_than_one_read_arrives() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let outcomes = with_a_core(&protocol, || {
        (0..200)
            .map(|_| send_once_serving(&protocol, &all_nodes()))
            .collect::<Vec<_>>()
    })
    .stopped_cleanly();

    assert_eq!(outcomes.len(), 200);
    for outcome in &outcomes {
        let Ok(Reply::Ok(Answer::Nodes(lines))) = outcome else {
            panic!("expected the nodes, got {outcome:?}")
        };
        assert_eq!(lines.len(), 116);
    }
}

#[test]
fn a_second_serve_is_refused() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    let second = protocol_on(&dir);

    let (ready, second_served) = with_a_core(&protocol, || {
        let ready = send_once_serving(&protocol, &Request::UnsavedFiles);
        (ready, serve(&second))
    })
    .stopped_cleanly();

    assert!(is_unsaved_list(&ready), "{ready:?}");
    assert_eq!(second_served, Err(LinkError::AlreadyServing));
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(sockets(&dir))
        .unwrap();
    fs::write(socket_of(&dir), "").unwrap();

    let read =
        with_a_core(&protocol, || send_once_serving(&protocol, &read_now())).stopped_cleanly();

    assert_eq!(node_text(&read), NOW_TEXT);
}

#[test]
fn two_clients_replace_the_same_node_one_wins() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    let other_text = "fn now(&self) -> SystemTime {\n        // another\n        self.time\n    }";

    let (ready, replies) = with_a_core(&protocol, || {
        let ready = send_once_serving(&protocol, &Request::UnsavedFiles);
        let replies = std::thread::scope(|scope| {
            let first = scope.spawn(|| send(&protocol, &replace_now(NOW_COMMENTED)));
            let second = scope.spawn(|| send(&protocol, &replace_now(other_text)));
            [first.join().unwrap(), second.join().unwrap()]
        });
        (ready, replies)
    })
    .stopped_cleanly();

    assert!(is_unsaved_list(&ready), "{ready:?}");
    let replaced = replies
        .iter()
        .filter(|reply| matches!(reply, Ok(Reply::Ok(Answer::Replaced { .. }))))
        .count();
    let changed = replies
        .iter()
        .filter(|reply| matches!(reply, Ok(Reply::Refused(refusal)) if refusal.reason == "node_changed"))
        .count();
    assert_eq!((replaced, changed), (1, 1), "{replies:?}");
}

#[test]
fn no_core_says_so() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    assert_eq!(send(&protocol, &read_now()), Err(LinkError::NoCore));
}

#[test]
fn an_idle_client_does_not_keep_the_core_serving() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    let started = Instant::now();

    let (ready, idle, after) = with_a_core(&protocol, || {
        let ready = send_once_serving(&protocol, &Request::UnsavedFiles);
        let idle = UnixStream::connect(socket_of(&dir));
        // Connections are taken in order, so once this one is answered the idle one was taken.
        let after = send(&protocol, &Request::UnsavedFiles);
        (ready, idle, after)
    })
    .stopped_cleanly();

    // Without stopping its connections, the core would wait 30 seconds for the idle client.
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(is_unsaved_list(&ready), "{ready:?}");
    assert!(idle.is_ok(), "{idle:?}");
    assert!(is_unsaved_list(&after), "{after:?}");
}

#[test]
fn a_line_of_16_mib_with_no_line_end_is_a_bad_message() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let (ready, reply) = with_a_core(&protocol, || {
        let ready = send_once_serving(&protocol, &Request::UnsavedFiles);
        let reply = UnixStream::connect(socket_of(&dir)).and_then(|mut stream| {
            stream.write_all(&vec![b' '; LONGEST_REQUEST])?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line)?;
            Ok(line)
        });
        (ready, reply)
    })
    .stopped_cleanly();

    assert!(is_unsaved_list(&ready), "{ready:?}");
    let reply: Reply = serde_json::from_str(&reply.unwrap()).unwrap();
    let Reply::Refused(refusal) = reply else {
        panic!("expected a refusal, got {reply:?}");
    };
    assert_eq!(refusal.reason, "bad_message");
}

#[test]
fn a_socket_folder_others_can_read_is_refused() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    fs::create_dir(sockets(&dir)).unwrap();
    fs::set_permissions(sockets(&dir), fs::Permissions::from_mode(0o755)).unwrap();

    let refused = |error: Option<&LinkError>| matches!(error, Some(LinkError::Broken(text)) if text.contains("mode 0700") && text.contains("0755"));
    let served = serve(&protocol);
    let sent = send(&protocol, &read_now());

    assert!(refused(served.as_ref().err()), "{served:?}");
    assert!(refused(sent.as_ref().err()), "{sent:?}");
}

#[test]
fn a_socket_path_over_103_bytes_is_refused() {
    let dir = repository();
    let deep = dir.path().join("d".repeat(100));
    let protocol = protocol_with_sockets_in(&dir, &deep);

    let too_long = |error: Option<&LinkError>| matches!(error, Some(LinkError::Broken(text)) if text.starts_with("socket path too long"));
    let served = serve(&protocol);
    let sent = send(&protocol, &read_now());

    assert!(too_long(served.as_ref().err()), "{served:?}");
    assert!(too_long(sent.as_ref().err()), "{sent:?}");
    assert!(!deep.exists());
}

/// The lock file of a test's repository, beside its socket: `<16 hex digits>.lock`.
fn lock_of(dir: &TempDir) -> PathBuf {
    socket_of(dir).with_extension("lock")
}

/// The names in the socket's folder of a test, in order.
fn names_in_the_socket_folder(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(sockets(dir))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_socket_is_only_the_user_s_and_no_probe_is_left() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let (ready, mode, names) = with_a_core(&protocol, || {
        let ready = send_once_serving(&protocol, &Request::UnsavedFiles);
        let mode = fs::metadata(socket_of(&dir)).map(|found| found.permissions().mode() & 0o777);
        (ready, mode, names_in_the_socket_folder(&dir))
    })
    .stopped_cleanly();

    assert!(is_unsaved_list(&ready), "{ready:?}");
    assert_eq!(
        mode.map(|mode| format!("{mode:o}")).ok(),
        Some("600".to_string())
    );
    let socket = socket_of(&dir)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let lock = lock_of(&dir)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut expected = vec![lock.clone(), socket];
    expected.sort();
    assert_eq!(names, expected);
    assert_eq!(names_in_the_socket_folder(&dir), [lock]);
}

#[test]
fn a_lock_file_that_is_a_link_is_refused() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(sockets(&dir))
        .unwrap();
    let elsewhere = dir.path().join("elsewhere.lock");
    fs::write(&elsewhere, "").unwrap();
    std::os::unix::fs::symlink(&elsewhere, lock_of(&dir)).unwrap();

    let refused = |error: Option<&LinkError>| matches!(error, Some(LinkError::Broken(text)) if text.contains("lock file"));
    let sent = send(&protocol, &read_now());
    // Asserted before `serve`, which would serve for ever if the link were followed.
    assert!(refused(sent.as_ref().err()), "{sent:?}");
    let served = serve(&protocol);

    assert!(refused(served.as_ref().err()), "{served:?}");
}
