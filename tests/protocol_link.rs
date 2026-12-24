//! `protocol`'s `listen`, `serve` and `send` over the in-memory link: no socket, one thread
//! serving. And how a refusal of the core's sockets reaches the caller, with a double that refuses.

mod support;

use std::sync::Arc;

use sorcerer_ide::platform::adapters::refused_core_sockets::RefusedCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::CoreSocketsError;
use sorcerer_ide::protocol::commands::listen::listen;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Answer, LinkError, Reply, Request};
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, VERSION_A};

fn protocol_with_version_a() -> Protocol {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    Protocol::in_memory(Arc::new(workspace))
}

fn stop() -> Request {
    Request::Stop { discard: false }
}

#[test]
fn serve_and_send_in_memory() {
    let protocol = protocol_with_version_a();
    let listening = listen(&protocol).unwrap();

    let served = std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(&protocol, listening));

        let nodes = Request::Nodes {
            file: A_PATH.to_string(),
            kind: None,
            lines: None,
        };
        let Ok(Reply::Ok(Answer::Nodes(lines))) = send(&protocol, &nodes) else {
            panic!("expected the nodes");
        };
        assert_eq!(lines.len(), 116);
        assert_eq!(send(&protocol, &stop()), Ok(Reply::Ok(Answer::Stopped)));

        serving.join().unwrap()
    });

    assert_eq!(served, Ok(()));
}

#[test]
fn send_after_the_core_stopped_gives_no_core() {
    let protocol = protocol_with_version_a();
    let listening = listen(&protocol).unwrap();
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(&protocol, listening));
        send(&protocol, &stop()).unwrap();
        serving.join().unwrap().unwrap();
    });

    assert_eq!(send(&protocol, &stop()), Err(LinkError::NoCore));
}

#[test]
fn a_core_listens_once_at_a_time_in_memory() {
    let protocol = protocol_with_version_a();

    let listening = listen(&protocol).unwrap();
    assert_eq!(listen(&protocol).err(), Some(LinkError::AlreadyServing));

    drop(listening);
    assert_eq!(send(&protocol, &stop()), Err(LinkError::NoCore));
    assert!(listen(&protocol).is_ok());
}

#[test]
fn a_refusal_of_the_sockets_reaches_the_caller() {
    let refusals = [
        (CoreSocketsError::NoCore, LinkError::NoCore),
        (CoreSocketsError::AlreadyServing, LinkError::AlreadyServing),
        (
            CoreSocketsError::NotOnThisSystem,
            LinkError::NotOnThisSystem,
        ),
        (
            CoreSocketsError::Broken("no room".to_string()),
            LinkError::Broken("no room".to_string()),
        ),
    ];
    for (refusal, expected) in refusals {
        let (workspace, _disk) = Workspace::in_memory();
        let sockets = Arc::new(RefusedCoreSockets::with(refusal));
        let protocol = Protocol::real(Arc::new(workspace), sockets);

        assert_eq!(listen(&protocol).err(), Some(expected.clone()));
        assert_eq!(send(&protocol, &stop()), Err(expected));
    }
}
