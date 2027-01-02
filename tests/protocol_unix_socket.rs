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

use sorcerer_ide::agents::main::Agents;

use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::CoreSocket;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::listen::listen;
use sorcerer_ide::protocol::commands::next_reply::next_reply;
use sorcerer_ide::protocol::commands::push::push;
use sorcerer_ide::protocol::commands::push_tasks::push_tasks;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::commands::watch::watch;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Message, Push, Reply, Request, WireNode,
};
use sorcerer_ide::workspace::main::Workspace;
use support::task_core::says;
use support::watched_core::{
    WatchedCore, all_until_closed, assert_a_client_can_close_its_connection,
    assert_a_connection_holds_the_block_of_its_cursor, assert_an_added_block_reaches_every_watcher,
    assert_closed_watchers_can_watch_again, assert_each_reply_came_before_its_push,
    changes_of_1_kib, next, next_ones, read_while_typing_200_edits, summary, typed_at,
};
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
    let (workspace, _) = Workspace::real(root.to_path_buf());
    let workspace = Arc::new(workspace);
    let agents = Arc::new(Agents::real(root));
    let documents = Arc::new(Documents::real(Arc::clone(&workspace), root));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let sockets = Arc::new(UnixCoreSockets::in_folder(folder, root));
    let definitions = support::definitions_over(&workspace);
    Protocol::real(
        workspace,
        agents,
        documents,
        definitions,
        review,
        tasks,
        sockets,
    )
}

fn socket_of(dir: &TempDir) -> PathBuf {
    UnixCoreSockets::in_folder(&sockets(dir), dir.path()).path_of(CoreSocket::Requests)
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
/// (discarding unsaved edits). The socket is bound before the thread starts, so the first request
/// finds the core. Nothing is asserted while the core serves: a failed assertion there would leave
/// the core running and the test waiting on it for ever.
fn with_a_core<T: Send>(protocol: &Protocol, while_serving: impl FnOnce() -> T + Send) -> Run<T> {
    let listening = listen(protocol).unwrap();
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(protocol, listening));
        let outcome = while_serving();
        let stopped = send(protocol, &Request::Stop { discard: true });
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

    let read = with_a_core(&protocol, || send(&protocol, &read_now())).stopped_cleanly();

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
            .map(|_| send(&protocol, &all_nodes()))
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
        let ready = send(&protocol, &Request::UnsavedFiles);
        (ready, listen(&second).map(|_| ()))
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

    let read = with_a_core(&protocol, || send(&protocol, &read_now())).stopped_cleanly();

    assert_eq!(node_text(&read), NOW_TEXT);
}

#[test]
fn two_clients_replace_the_same_node_one_wins() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    let other_text = "fn now(&self) -> SystemTime {\n        // another\n        self.time\n    }";

    let (ready, replies) = with_a_core(&protocol, || {
        let ready = send(&protocol, &Request::UnsavedFiles);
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
        let ready = send(&protocol, &Request::UnsavedFiles);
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
        let ready = send(&protocol, &Request::UnsavedFiles);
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

/// Ten seconds from now: long enough for any reply, short enough that a test which gets none fails
/// rather than waiting for ever.
fn soon() -> Option<Instant> {
    Some(Instant::now() + Duration::from_secs(10))
}

fn document_text(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}

#[test]
fn three_requests_on_one_watching_connection_get_three_replies() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let watched = with_a_core(&protocol, || {
        watch(&protocol, "main").map(|watched| {
            let first = next_reply(&watched, soon());
            // All three go before any reply is read, so lines that arrive together are kept apart.
            let asked = [read_now(), document_text("main"), read_now()]
                .iter()
                .map(|request| ask(&watched, request))
                .collect::<Vec<_>>();
            let replies = (0..3)
                .map(|_| next_reply(&watched, soon()))
                .collect::<Vec<_>>();
            (first, asked, replies)
        })
    })
    .stopped_cleanly();

    let (first, asked, replies) = watched.unwrap();
    assert!(
        matches!(first, Ok(Some(Reply::Ok(Answer::Document(_))))),
        "{first:?}"
    );
    assert_eq!(asked, vec![Ok(()), Ok(()), Ok(())]);
    let replies = replies
        .into_iter()
        .map(|reply| reply.transpose().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(node_text(&replies[0]), NOW_TEXT);
    assert!(
        matches!(replies[1], Ok(Reply::Ok(Answer::Document(_)))),
        "{:?}",
        replies[1]
    );
    assert_eq!(node_text(&replies[2]), NOW_TEXT);
}

#[test]
fn a_watcher_dropped_and_a_stop_after_it_lets_serve_return() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let first = with_a_core(&protocol, || {
        watch(&protocol, "main").map(|watched| {
            let first = next_reply(&watched, soon());
            drop(watched);
            first
        })
    })
    .stopped_cleanly();

    assert!(
        matches!(first, Ok(Ok(Some(Reply::Ok(Answer::Document(_)))))),
        "{first:?}"
    );
}

#[test]
fn a_watcher_still_connected_at_stop_lets_serve_return() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let watched = with_a_core(&protocol, || {
        watch(&protocol, "main").map(|watched| {
            let first = next_reply(&watched, soon());
            (watched, first)
        })
    })
    .stopped_cleanly();

    let (watched, first) = watched.unwrap();
    assert!(
        matches!(first, Ok(Some(Reply::Ok(Answer::Document(_))))),
        "{first:?}"
    );
    assert_eq!(next_reply(&watched, soon()), Err(LinkError::NoCore));
}

#[test]
fn a_line_of_16_mib_on_a_watching_connection_closes_only_that_connection() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let (lines, after) = with_a_core(&protocol, || {
        let lines = UnixStream::connect(socket_of(&dir)).and_then(|mut stream| {
            stream.write_all(b"{\"ask\":\"watch\",\"document\":\"main\"}\n")?;
            let mut reader = BufReader::new(stream.try_clone()?);
            let mut watched = String::new();
            reader.read_line(&mut watched)?;
            stream.write_all(&vec![b' '; LONGEST_REQUEST])?;
            let mut refused = String::new();
            reader.read_line(&mut refused)?;
            let mut end = String::new();
            let at_the_end = reader.read_line(&mut end)?;
            Ok((watched, refused, at_the_end))
        });
        (lines, send(&protocol, &Request::UnsavedFiles))
    })
    .stopped_cleanly();

    let (watched, refused, at_the_end) = lines.unwrap();
    let watched: Reply = serde_json::from_str(&watched).unwrap();
    assert!(
        matches!(watched, Reply::Ok(Answer::Document(_))),
        "{watched:?}"
    );
    let Reply::Refused(refusal) = serde_json::from_str(&refused).unwrap() else {
        panic!("expected a refusal, got {refused}");
    };
    assert_eq!(refusal.reason, "bad_message");
    assert_eq!(at_the_end, 0);
    assert!(is_unsaved_list(&after), "{after:?}");
}

/// A core over the repository in `dir` whose events the test passes on.
fn watched_core_on(dir: &TempDir) -> WatchedCore {
    let root = dir.path();
    let (workspace, announced) = Workspace::real(root.to_path_buf());
    let sockets = Arc::new(UnixCoreSockets::in_folder(&sockets(dir), root));
    WatchedCore::over(
        workspace,
        announced,
        |workspace, agents, documents, definitions, review, tasks| {
            Protocol::real(
                workspace,
                agents,
                documents,
                definitions,
                review,
                tasks,
                sockets,
            )
        },
    )
}

#[test]
fn a_push_crosses_the_socket() {
    let dir = repository();
    let core = watched_core_on(&dir);

    let (reply, own, others) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let [typing, reading] = [core.watching("main"), core.watching("main")];
        ask(&typing, &typed_at(&block, 1037, "(")).unwrap();
        let reply = next(&typing);
        core.pass_on();
        (reply, next(&typing), next(&reading))
    });

    assert_eq!(summary(&reply), "typed 1");
    assert_eq!(summary(&own), "pushed 1");
    assert_eq!(own, others);
}

#[test]
fn a_reply_comes_before_the_push_its_edit_caused_over_the_socket() {
    let dir = repository();
    let core = watched_core_on(&dir);

    let read = core.while_serving(|| read_while_typing_200_edits(&core));

    assert_each_reply_came_before_its_push(&read);
}

#[test]
fn an_added_block_reaches_every_watcher_over_the_socket() {
    let dir = repository();
    assert_an_added_block_reaches_every_watcher(&watched_core_on(&dir));
}

/// The push is made while the text of the request is parsed, which it is then refused for.
#[test]
fn a_push_made_while_a_request_is_refused_comes_after_the_refusal() {
    let dir = repository();
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let agents = Arc::new(Agents::real(dir.path()));
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let definitions = support::definitions_over(&workspace);
    let protocol = Arc::new(Protocol::real(
        workspace,
        agents,
        documents,
        definitions,
        review,
        tasks,
        Arc::new(UnixCoreSockets::in_folder(&sockets(&dir), dir.path())),
    ));

    let (read_first, refused, pushed) = with_a_core(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        next(&watched);
        ask(&watched, &read_now()).unwrap();
        let read_first = next(&watched);
        let pushing = Arc::clone(&protocol);
        parses.during_the_next(move || push(&pushing, changes_of_1_kib(1)));
        ask(&watched, &replace_now("fn now( {")).unwrap();
        (read_first, next(&watched), next(&watched))
    })
    .stopped_cleanly();

    assert!(matches!(read_first, Message::Reply(Reply::Ok(_))));
    assert!(
        matches!(&refused, Message::Reply(Reply::Refused(_))),
        "{refused:?}"
    );
    assert_eq!(summary(&pushed), "pushed 1");
}

#[test]
fn an_edit_that_names_no_last_change_is_a_bad_message() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let line = with_a_core(&protocol, || {
        let mut client = UnixStream::connect(socket_of(&dir)).unwrap();
        let edit = r#"{"block":1,"version":"5613ed51","range":[1037,1037],"text":"("}"#;
        let typing =
            format!("{{\"ask\":\"type_in_blocks\",\"document\":\"main\",\"edits\":[{edit}]}}\n");
        client.write_all(typing.as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(client).read_line(&mut line).unwrap();
        line
    })
    .stopped_cleanly();

    let Reply::Refused(refusal) = serde_json::from_str(&line).unwrap() else {
        panic!("expected a refusal, got {line}");
    };
    assert_eq!(refusal.reason, "bad_message");
    assert!(refusal.text.contains("last_change"), "{}", refusal.text);
}

/// A window that is newer than the core asks for it. The window knows by the text that the core is older, so a core has to
/// go on saying it in these words.
#[test]
fn a_request_that_the_core_does_not_know_is_refused_and_the_connection_goes_on() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let lines = with_a_core(&protocol, || {
        let mut client = UnixStream::connect(socket_of(&dir)).unwrap();
        let asked = "{\"ask\":\"watch\",\"document\":\"main\"}\n{\"ask\":\"of_tomorrow\"}\n";
        client.write_all(asked.as_bytes()).unwrap();
        client.write_all(asked.as_bytes()).unwrap();
        client.write_all(b"{\"ask\":\"unsaved_files\"}\n").unwrap();
        let lines = BufReader::new(client).lines().take(5);
        lines.map(Result::unwrap).collect::<Vec<String>>()
    })
    .stopped_cleanly();

    for of_tomorrow in [&lines[1], &lines[3]] {
        let Reply::Refused(refusal) = serde_json::from_str(of_tomorrow).unwrap() else {
            panic!("expected a refusal, got {of_tomorrow}");
        };
        assert_eq!(refusal.reason, "bad_message");
        let says = "The message is not a request: unknown variant `of_tomorrow`, expected one of";
        assert!(refusal.text.starts_with(says), "{}", refusal.text);
    }
    let last: Reply = serde_json::from_str(&lines[4]).unwrap();
    assert!(matches!(last, Reply::Ok(_)), "{last:?}");
}

/// Neither the pushes, nor the other watcher, nor the stop at the end waits for the slow one.
#[test]
fn a_slow_reader_does_not_block_a_push() {
    let dir = repository();
    let core = watched_core_on(&dir);
    let started = Instant::now();

    let (read, _slow) = core.while_serving(|| {
        let [slow, reading] = [core.watching("main"), core.watching("main")];
        for event in changes_of_1_kib(2_000) {
            push(&core.protocol, vec![event]);
        }
        (next_ones(&reading, 2_000), slow)
    });

    let in_order = (1..=2_000).map(|number| format!("pushed {number}"));
    assert!(read.iter().map(summary).eq(in_order));
    // One write to the slow one waits 30 seconds for it.
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// A window from before an agent's words came in pieces could not read such a push, and would close its link. It gets the whole
/// list each time, and a window of now gets what was added.
#[test]
fn a_window_that_does_not_hear_progress_gets_the_whole_list() {
    let dir = repository();
    let core = watched_core_on(&dir);

    let (older, newer) = core.while_serving(|| {
        let mut older = UnixStream::connect(socket_of(&dir)).unwrap();
        older
            .write_all(b"{\"ask\":\"watch\",\"document\":\"main\"}\n")
            .unwrap();
        let mut older = BufReader::new(older).lines().map(Result::unwrap);
        older.next().unwrap();
        let newer = core.watching("main");
        let asked = "{\"ask\":\"give_at_no_code\",\"asked\":\"an_answer\",\"instruction\":\"why\"}";
        send(&core.protocol, &serde_json::from_str(asked).unwrap()).unwrap();
        core.programs.prints(0, says("I look"));
        push_tasks(&core.protocol);
        core.programs.prints(0, says("I look at it."));
        push_tasks(&core.protocol);
        let older: Vec<String> = older.take(2).collect();
        (older, next_ones(&newer, 2))
    });

    let read = |line: &String| serde_json::from_str::<Message>(line).unwrap();
    let told: Vec<Message> = older.iter().map(read).collect();
    let Message::Push(Push::Tasks { working: 1, tasks }) = &told[1] else {
        panic!("expected all tasks, got {told:?}");
    };
    assert_eq!(tasks[0].words, "I look at it.");
    assert_eq!(told[0], newer[0]);
    let is_progress = matches!(newer[1], Message::Push(Push::Progress { .. }));
    assert!(is_progress, "{newer:?}");
}

#[test]
fn a_watcher_that_never_reads_is_closed_and_the_others_are_not() {
    let dir = repository();
    let core = watched_core_on(&dir);

    let (read, answered) = core.while_serving(|| {
        let idle = core.watching("main");
        // 10,000 may wait, and the system holds some hundreds beside them.
        push(&core.protocol, changes_of_1_kib(12_000));
        let read = all_until_closed(&idle);
        (read, send(&core.protocol, &document_text("main")))
    });

    assert!(read.len() < 2_000, "{} pushes were read", read.len());
    let in_order = (1..=read.len()).map(|number| format!("pushed {number}"));
    assert!(read.iter().map(summary).eq(in_order));
    assert!(matches!(answered, Ok(Reply::Ok(Answer::Document(_)))));
}

#[test]
fn closed_watchers_can_watch_again_over_the_socket() {
    let dir = repository();
    assert_closed_watchers_can_watch_again(&watched_core_on(&dir));
}

#[test]
fn a_client_can_close_its_connection_over_the_socket() {
    let dir = repository();
    assert_a_client_can_close_its_connection(&watched_core_on(&dir));
}

#[test]
fn a_connection_holds_the_block_of_its_cursor_over_the_socket() {
    let dir = repository();
    assert_a_connection_holds_the_block_of_its_cursor(&watched_core_on(&dir));
}

#[test]
fn what_a_client_asked_before_it_ended_its_input_is_answered() {
    let dir = repository();
    let core = watched_core_on(&dir);

    let lines = core.while_serving(|| {
        let mut client = UnixStream::connect(socket_of(&dir)).unwrap();
        let watch = "{\"ask\":\"watch\",\"document\":\"main\"}\n";
        let text = "{\"ask\":\"document_text\",\"document\":\"main\"}\n";
        client
            .write_all([watch, text, text].concat().as_bytes())
            .unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        BufReader::new(client)
            .lines()
            .collect::<Result<Vec<_>, _>>()
    });

    assert_eq!(lines.unwrap().len(), 3);
}

#[test]
fn a_stop_asked_by_a_watcher_is_answered() {
    let dir = repository();
    let protocol = protocol_on(&dir);

    let (stopped, after, served) = std::thread::scope(|scope| {
        let listening = listen(&protocol).unwrap();
        let serving = scope.spawn(|| serve(&protocol, listening));
        let watched = watch(&protocol, "main").unwrap();
        let _document = next_reply(&watched, soon());
        ask(&watched, &Request::Stop { discard: true }).unwrap();
        let stopped = next_reply(&watched, soon());
        let after = next_reply(&watched, soon());
        (stopped, after, serving.join().unwrap())
    });

    assert_eq!(stopped, Ok(Some(Reply::Ok(Answer::Stopped))));
    assert_eq!(after, Err(LinkError::NoCore));
    assert_eq!(served, Ok(()));
}

#[test]
fn a_socket_folder_others_can_read_is_refused() {
    let dir = repository();
    let protocol = protocol_on(&dir);
    fs::create_dir(sockets(&dir)).unwrap();
    fs::set_permissions(sockets(&dir), fs::Permissions::from_mode(0o755)).unwrap();

    let refused = |error: Option<&LinkError>| matches!(error, Some(LinkError::Broken(text)) if text.contains("mode 0700") && text.contains("0755"));
    let served = listen(&protocol).map(|_| ());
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
    let served = listen(&protocol).map(|_| ());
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
        let ready = send(&protocol, &Request::UnsavedFiles);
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
    let served = listen(&protocol).map(|_| ());

    assert!(refused(sent.as_ref().err()), "{sent:?}");
    assert!(refused(served.as_ref().err()), "{served:?}");
}
