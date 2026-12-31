//! A link that is closed from this end, and one whose requests are written on a thread of their own: what
//! becomes of those who wait on it, and of what was asked.

mod support;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::{LinkError, Message, Request};
use sorcerer_ide_view::link::asked_on_a_thread::AskedOnAThread;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use support::TestCore;

/// How long a test waits for what is to come before it fails. It never decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

fn document_text(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}

/// Closes `link`, which has given its document, while another thread waits for the next message.
fn assert_closing_it_ends_the_wait(link: &dyn CoreLink) {
    assert!(matches!(link.next(None), Ok(Some(Message::Reply(_)))));

    let waited = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| link.next(None));
        link.close();
        waiting.join().unwrap()
    });

    assert_eq!(waited, Err(LinkError::NoCore));
    assert_eq!(link.ask(&document_text("main")), Err(LinkError::NoCore));
}

#[test]
fn closing_a_link_to_a_core_in_this_process() {
    let core = TestCore::with_version_a();
    assert_closing_it_ends_the_wait(&InProcessCoreLink::watching(&core.core, "main").unwrap());
    assert!(InProcessCoreLink::watching(&core.core, "main").is_ok());
}

#[cfg(unix)]
#[test]
fn closing_a_link_over_the_socket() {
    use sorcerer_ide::agents::main::Agents;
    use sorcerer_ide::definitions::main::Definitions;
    use sorcerer_ide::documents::main::Documents;
    use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
    use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
    use sorcerer_ide::protocol::main::Protocol;
    use sorcerer_ide::review::main::Review;
    use sorcerer_ide::tasks::main::Tasks;
    use sorcerer_ide::workspace::main::Workspace;
    use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};
    use sorcerer_ide_view::link::socket_core_link::SocketCoreLink;

    let dir = tempfile::TempDir::new().unwrap();
    let sockets = dir.path().join("s");
    let (workspace, announced) = Workspace::real(dir.path().to_path_buf());
    let workspace = Arc::new(workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let definitions = Arc::new(Definitions::in_memory(Arc::clone(&workspace)));
    let agents = Arc::new(Agents::real(dir.path()));
    let clock = FixedClock::at(std::time::SystemTime::UNIX_EPOCH);
    let review = Arc::new(Review::in_memory(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        Arc::new(clock),
    ));
    let tasks = Arc::new(Tasks::real(
        Arc::clone(&documents),
        Arc::clone(&agents),
        sorcerer_ide::tasks::ToolsOfTasks::default(),
    ));
    let protocol = Arc::new(Protocol::real(
        Arc::clone(&workspace),
        agents,
        Arc::clone(&documents),
        Arc::clone(&definitions),
        Arc::clone(&review),
        Arc::clone(&tasks),
        Arc::new(UnixCoreSockets::in_folder(&sockets, dir.path())),
    ));
    let _core = InProcessCore::serving(InProcessParts {
        protocol,
        workspace,
        documents,
        definitions,
        review,
        tasks,
        announced,
    })
    .unwrap();
    let watching = || SocketCoreLink::watching_in_folder(&sockets, dir.path(), "main").unwrap();

    assert_closing_it_ends_the_wait(&watching());
    assert!(matches!(watching().next(None), Ok(Some(Message::Reply(_)))));
}

// --- Requests written on a thread of their own -----------------------------------------------------

/// What a write on a [`LinkByHand`] does.
#[derive(Clone, Copy)]
enum Writes {
    /// It waits until the link is closed: the core reads nothing.
    Wait,
    Fail,
}

/// A link to no core, which tells of each request that it is given to write, and when it is dropped.
struct LinkByHand {
    writes: Writes,
    told: Sender<String>,
    is_closed: Mutex<bool>,
    closed: Condvar,
}

impl LinkByHand {
    fn whose_writes(writes: Writes) -> (Arc<LinkByHand>, Receiver<String>) {
        let (told, tells) = channel();
        let link = LinkByHand {
            writes,
            told,
            is_closed: Mutex::new(false),
            closed: Condvar::new(),
        };
        (Arc::new(link), tells)
    }

    fn wait_until_it_is_closed(&self) {
        let is_closed = self.is_closed.lock().unwrap();
        drop(self.closed.wait_while(is_closed, |closed| !*closed));
    }
}

impl CoreLink for LinkByHand {
    fn ask(&self, request: &Request) -> Result<(), LinkError> {
        let Request::DocumentText { document } = request else {
            panic!("no test asks {request:?}");
        };
        self.told.send(document.clone()).unwrap();
        match self.writes {
            Writes::Wait => self.wait_until_it_is_closed(),
            Writes::Fail => {}
        }
        Err(LinkError::NoAnswer)
    }

    fn next(&self, _: Option<Instant>) -> Result<Option<Message>, LinkError> {
        self.wait_until_it_is_closed();
        Err(LinkError::NoCore)
    }

    fn close(&self) {
        *self.is_closed.lock().unwrap() = true;
        self.closed.notify_all();
    }
}

impl Drop for LinkByHand {
    fn drop(&mut self) {
        // The test may have ended without waiting for it.
        let _ = self.told.send("dropped".to_string());
    }
}

/// What the link told until it was dropped, which it is once the thread that writes has ended.
fn told_until_dropped(tells: &Receiver<String>) -> Vec<String> {
    std::iter::from_fn(|| match tells.recv_timeout(WAIT) {
        Ok(told) if told == "dropped" => None,
        told => Some(told.expect("the link was not dropped")),
    })
    .collect()
}

#[test]
fn requests_reach_the_core_in_the_order_they_were_asked() {
    let core = TestCore::with_version_a();
    let recording = Arc::new(core.watching_main());
    let link = AskedOnAThread::over(Arc::clone(&recording) as Arc<dyn CoreLink>);
    let documents: Vec<String> = (0..200).map(|number| format!("d{number}")).collect();

    for document in &documents {
        link.ask(&document_text(document)).unwrap();
    }

    for _ in 0..=documents.len() {
        recording.next_soon();
    }
    let asked = recording.requests_seen();
    let in_order = documents.iter().map(|document| document_text(document));
    assert!(asked.into_iter().skip(1).eq(in_order));
}

/// The core reads nothing. Whoever asks goes on, and a close ends the write and drops what waits.
#[test]
fn a_write_that_waits_holds_up_nobody() {
    let (by_hand, tells) = LinkByHand::whose_writes(Writes::Wait);
    let link = AskedOnAThread::over(by_hand);

    for document in ["first", "second"] {
        assert_eq!(link.ask(&document_text(document)), Ok(()));
    }
    assert_eq!(tells.recv_timeout(WAIT).as_deref(), Ok("first"));
    link.close();

    assert_eq!(link.next(None), Err(LinkError::NoCore));
    drop(link);
    assert!(told_until_dropped(&tells).is_empty());
}

#[test]
fn a_link_that_is_dropped_ends_its_thread_in_the_middle_of_a_write() {
    let (by_hand, tells) = LinkByHand::whose_writes(Writes::Wait);
    let link = AskedOnAThread::over(by_hand);
    link.ask(&document_text("first")).unwrap();
    assert_eq!(tells.recv_timeout(WAIT).as_deref(), Ok("first"));

    drop(link);

    assert!(told_until_dropped(&tells).is_empty());
}

/// Nothing comes back for a request that was lost, so the link ends, and whoever reads it is told.
#[test]
fn a_request_that_cannot_be_written_closes_the_link() {
    let (by_hand, tells) = LinkByHand::whose_writes(Writes::Fail);
    let link = AskedOnAThread::over(by_hand);

    link.ask(&document_text("first")).unwrap();
    // The thread may have ended by now, or not yet.
    let _ = link.ask(&document_text("second"));

    assert_eq!(link.next(None), Err(LinkError::NoCore));
    drop(link);
    assert_eq!(told_until_dropped(&tells), ["first"]);
}

/// Nothing was asked, so the thread is in no write that could fail. It ends at the close all the same.
#[test]
fn a_closed_link_that_was_idle_refuses_what_is_asked_later() {
    let (by_hand, tells) = LinkByHand::whose_writes(Writes::Wait);
    let link = AskedOnAThread::over(by_hand);

    link.close();

    assert_eq!(link.ask(&document_text("late")), Err(LinkError::NoCore));
    drop(link);
    assert!(told_until_dropped(&tells).is_empty());
}
