//! `protocol`'s `serve` and `send` over the in-memory link: no socket, one thread serving.

mod support;

use std::sync::Arc;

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

    let served = std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(&protocol));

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
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(&protocol));
        send(&protocol, &stop()).unwrap();
        serving.join().unwrap().unwrap();
    });

    assert_eq!(send(&protocol, &stop()), Err(LinkError::NoCore));
}
