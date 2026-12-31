//! `protocol`'s `listen`, `serve` and `send` over the in-memory link: no socket, one thread
//! serving. And how a refusal of the core's sockets reaches the caller, with a double that refuses.

mod support;

use std::io;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use sorcerer_ide::agents::main::Agents;

use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::platform::adapters::refused_core_sockets::RefusedCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use sorcerer_ide::protocol::commands::listen::listen;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Answer, LinkError, Reply, Request};
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, VERSION_A};

fn agents() -> Arc<Agents> {
    let clock = FixedClock::at(std::time::SystemTime::UNIX_EPOCH);
    Arc::new(Agents::in_memory(Arc::new(clock)))
}

/// The protocol over `workspace`, with the documents feature built over the same workspace.
fn protocol_over(workspace: Workspace) -> Protocol {
    let workspace = Arc::new(workspace);
    let agents = agents();
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
    let definitions = support::definitions_over(&workspace);
    Protocol::in_memory(workspace, agents, documents, definitions, review, tasks)
}

fn protocol_with_version_a() -> Protocol {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    protocol_over(workspace)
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
        let protocol = protocol_on(Arc::new(RefusedCoreSockets::with(refusal)));

        assert_eq!(listen(&protocol).err(), Some(expected.clone()));
        assert_eq!(send(&protocol, &stop()), Err(expected));
    }
}

/// The protocol of the program, on `sockets`.
fn protocol_on(sockets: Arc<dyn CoreSockets>) -> Protocol {
    let (workspace, _disk) = Workspace::in_memory();
    let workspace = Arc::new(workspace);
    let agents = agents();
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = support::review_over(&workspace, &agents, &documents);
    let tasks = support::tasks_over(&agents, &documents);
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

/// The writing and the reading have 30 seconds together, as the command line says. It is seen from the moment that the
/// reading is given, so nobody waits here.
#[test]
fn a_request_and_its_reply_share_30_seconds() {
    let core = Arc::new(ACoreThatNeverAnswers::default());
    let protocol = protocol_on(Arc::clone(&core) as Arc<dyn CoreSockets>);

    assert_eq!(send(&protocol, &stop()), Err(LinkError::NoAnswer));

    let written = core.written.get().unwrap();
    let read_until = core.read_until.get().unwrap();
    assert!(*read_until <= *written + Duration::from_secs(30));
}

/// A core that takes a request and never answers, and its one connection: when a request came to be written, and until
/// when the reply was waited for.
#[derive(Clone, Default)]
struct ACoreThatNeverAnswers {
    written: Arc<OnceLock<Instant>>,
    read_until: Arc<OnceLock<Instant>>,
}

impl CoreSockets for ACoreThatNeverAnswers {
    fn listen(&self, _socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError> {
        Err(CoreSocketsError::AlreadyServing)
    }

    fn connect(&self, _socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError> {
        Ok(Arc::new(self.clone()))
    }
}

impl Connection for ACoreThatNeverAnswers {
    fn read(&self, _buffer: &mut [u8], until: Option<Instant>) -> io::Result<usize> {
        self.read_until.set(until.unwrap()).unwrap();
        Err(io::ErrorKind::TimedOut.into())
    }

    fn write_all(&self, _bytes: &[u8]) -> io::Result<()> {
        self.written.set(Instant::now()).unwrap();
        Ok(())
    }

    fn end_writing(&self) {}

    fn close(&self) {}
}

#[test]
fn a_panic_answers_that_request_and_the_core_goes_on() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    disk.write("bad.rs", "fn bad() {}\n");
    disk.panic_when_read("bad.rs");
    let protocol = protocol_over(workspace);
    let listening = listen(&protocol).unwrap();

    // The panic's message on standard error is expected: it is the fault this test plays.
    let served = std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve(&protocol, listening));

        let nodes_of = |file: &str| Request::Nodes {
            file: file.to_string(),
            kind: None,
            lines: None,
        };
        let Ok(Reply::Refused(refusal)) = send(&protocol, &nodes_of("bad.rs")) else {
            panic!("expected a refusal");
        };
        assert_eq!(refusal.reason, "core_fault");
        assert_eq!(
            refusal.text,
            "the core failed on this request. `sorcerer-ide status` lists what is unsaved."
        );
        let Ok(Reply::Ok(Answer::Nodes(lines))) = send(&protocol, &nodes_of(A_PATH)) else {
            panic!("expected the nodes");
        };
        assert_eq!(lines.len(), 116);
        assert_eq!(send(&protocol, &stop()), Ok(Reply::Ok(Answer::Stopped)));

        serving.join().unwrap()
    });

    assert_eq!(served, Ok(()));
}
