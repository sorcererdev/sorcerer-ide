//! `protocol`'s connection that stays open: a client that sends `Watch` keeps its connection, and
//! its later requests are answered on it, in order. Everything is in memory over version A of
//! `fixed_clock.rs`, with one thread serving.

mod support;

use std::sync::Arc;
use std::time::Instant;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::listen::listen;
use sorcerer_ide::protocol::commands::next_reply::next_reply;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::commands::watch::watch;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Reply, Request, WireDocument, WireNode, WirePlace,
};
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, VERSION_A};

fn protocol_with_version_a() -> Protocol {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let clock = FixedClock::at(std::time::SystemTime::UNIX_EPOCH);
    let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let definitions = support::definitions_over(&workspace);
    Protocol::in_memory(workspace, agents, documents, definitions, review, tasks)
}

/// Runs `test` while a core serves `protocol` on another thread, and gives what `test` gave with
/// what `serve` returned.
///
/// The core is stopped at the end (discarding unsaved edits), also when `test` panics, so a failed
/// assertion fails the test rather than leaving it waiting on the core for ever.
fn while_serving<T>(protocol: &Protocol, test: impl FnOnce() -> T) -> (T, Result<(), LinkError>) {
    let listening = listen(protocol).unwrap();
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(protocol, listening));
        let outcome = {
            let _stopped = StoppedAtTheEnd(protocol);
            test()
        };
        (outcome, serving.join().unwrap())
    })
}

/// Sends `Stop` when it is dropped. A core that has stopped already gives `NoCore`, which is as
/// good.
struct StoppedAtTheEnd<'a>(&'a Protocol);

impl Drop for StoppedAtTheEnd<'_> {
    fn drop(&mut self) {
        let _ = send(self.0, &Request::Stop { discard: true });
    }
}

/// The file's own node, as the core reads it.
fn whole_file(protocol: &Protocol) -> WireNode {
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
        .find(|line| line.node.position == 0)
        .unwrap()
        .node
}

fn add_whole_file(protocol: &Protocol, document: &str) -> Request {
    Request::AddBlock {
        document: document.to_string(),
        file: A_PATH.to_string(),
        node: Some(whole_file(protocol)),
        at: None,
        place: WirePlace::Top,
    }
}

fn document_text(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}

/// The document in `reply`, which must be one.
fn document_in(reply: Result<Option<Reply>, LinkError>) -> WireDocument {
    match reply {
        Ok(Some(Reply::Ok(Answer::Document(document)))) => document,
        other => panic!("expected a document, got {other:?}"),
    }
}

#[test]
fn a_watcher_s_requests_are_answered_in_order() {
    let protocol = protocol_with_version_a();

    let ((first, added, text), served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        let first = next_reply(&watched, None);
        ask(&watched, &add_whole_file(&protocol, "main")).unwrap();
        ask(&watched, &document_text("main")).unwrap();
        (
            first,
            next_reply(&watched, None),
            next_reply(&watched, None),
        )
    });

    assert!(document_in(first).blocks.is_empty());
    assert!(
        matches!(added, Ok(Some(Reply::Ok(Answer::BlockAdded { .. })))),
        "{added:?}"
    );
    assert_eq!(document_in(text).blocks.len(), 1);
    assert_eq!(served, Ok(()));
}

#[test]
fn a_block_one_watcher_adds_is_in_the_text_the_other_asks_for() {
    let protocol = protocol_with_version_a();

    let (text, _served) = while_serving(&protocol, || {
        let adding = watch(&protocol, "main").unwrap();
        let asking = watch(&protocol, "main").unwrap();
        document_in(next_reply(&adding, None));
        document_in(next_reply(&asking, None));
        ask(&adding, &add_whole_file(&protocol, "main")).unwrap();
        let _added = next_reply(&adding, None);
        ask(&asking, &document_text("main")).unwrap();
        next_reply(&asking, None)
    });

    assert_eq!(document_in(text).blocks.len(), 1);
}

#[test]
fn a_one_shot_send_is_answered_while_a_watcher_is_connected() {
    let protocol = protocol_with_version_a();

    let ((sent, asked), _served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        document_in(next_reply(&watched, None));
        let sent = send(&protocol, &document_text("main"));
        ask(&watched, &document_text("main")).unwrap();
        (sent, next_reply(&watched, None))
    });

    assert!(
        matches!(sent, Ok(Reply::Ok(Answer::Document(_)))),
        "{sent:?}"
    );
    document_in(asked);
}

#[test]
fn a_wait_already_past_with_nothing_asked_gives_nothing() {
    let protocol = protocol_with_version_a();

    let (waited, _served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        document_in(next_reply(&watched, None));
        next_reply(&watched, Some(Instant::now()))
    });

    assert_eq!(waited, Ok(None));
}

#[test]
fn a_refused_watch_is_closed_after_its_reply() {
    let protocol = protocol_with_version_a();

    let ((refused, after), _served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "Main!").unwrap();
        (next_reply(&watched, None), next_reply(&watched, None))
    });

    let Ok(Some(Reply::Refused(refusal))) = refused else {
        panic!("expected a refusal, got {refused:?}");
    };
    assert_eq!(refusal.reason, "bad_document_name");
    assert_eq!(after, Err(LinkError::NoCore));
}

#[test]
fn a_stop_with_a_watcher_connected_ends_serving_and_the_watch() {
    let protocol = protocol_with_version_a();

    let ((stopped, after), served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        document_in(next_reply(&watched, None));
        let stopped = send(&protocol, &Request::Stop { discard: true });
        (stopped, next_reply(&watched, None))
    });

    assert_eq!(stopped, Ok(Reply::Ok(Answer::Stopped)));
    assert_eq!(served, Ok(()));
    assert_eq!(after, Err(LinkError::NoCore));
}

#[test]
fn a_watcher_dropped_before_its_reply_leaves_the_core_answering() {
    let protocol = protocol_with_version_a();

    let (sent, served) = while_serving(&protocol, || {
        let watched = watch(&protocol, "main").unwrap();
        ask(&watched, &document_text("main")).unwrap();
        drop(watched);
        send(&protocol, &document_text("main"))
    });

    assert!(
        matches!(sent, Ok(Reply::Ok(Answer::Document(_)))),
        "{sent:?}"
    );
    assert_eq!(served, Ok(()));
}
