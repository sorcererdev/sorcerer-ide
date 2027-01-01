//! A core whose events are passed on by the test: it plays the thread of the program that takes what
//! the workspace announces, lets the documents follow it, and pushes what they tell.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sorcerer_ide::agents::main::{Agents, TestPrograms};
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::commands::add_block::AddBlockRequest;
use sorcerer_ide::documents::commands::add_blocks::{AddBlocksRequest, AddedOrNot, add_blocks};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::commands::remove_blocks::{
    RemoveBlocksRequest, RemovedOrNot, remove_blocks,
};
use sorcerer_ide::documents::commands::set_role::{SetRoleRequest, set_role};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{
    AgentNamed, BlockChange, BlockEdit, BlockNumber, BlocksInside, DocumentEvent, DocumentName,
    DocumentsRefusal, FindingNumber, Place, Role,
};
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::close_watched::close_watched;
use sorcerer_ide::protocol::commands::close_watching::close_watching;
use sorcerer_ide::protocol::commands::listen::listen;
use sorcerer_ide::protocol::commands::next_message::next_message;
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::commands::serve::serve;
use sorcerer_ide::protocol::commands::tell_to_review::tell_to_review;
use sorcerer_ide::protocol::commands::watch::watch;
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Message, Push, Reply, Request, WireBlock, WireBlockEdit, WireNode, WirePlace,
};
use sorcerer_ide::review::commands::follow_changes::follow_changes as review_the_changes;
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::commands::changes_were_followed::changes_were_followed;
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::workspace::main::{Announced, Heard, TestDisk, Workspace};
use sorcerer_ide::workspace::{Author, ChangeNumber, Event, FilePath};

use super::definitions_over::definitions_over;
use super::document_core::{block_to_add, first_agent};
use super::review_over::review_over;
use super::tasks_over::tasks_over;
use super::{A_PATH, VERSION_A};

/// A core over version A of `fixed_clock.rs`, and what its workspace announces.
pub struct WatchedCore {
    pub protocol: Protocol,
    pub workspace: Arc<Workspace>,
    pub agents: Arc<Agents>,
    /// The programs of the tasks. None is started: a test writes what they print.
    pub programs: TestPrograms,
    pub tasks: Arc<Tasks>,
    /// The list of the repository. Nothing reads it but the test.
    pub definitions: Arc<Definitions>,
    pub documents: Arc<Documents>,
    review: Arc<Review>,
    announced: Announced,
}

impl WatchedCore {
    pub fn in_memory() -> WatchedCore {
        WatchedCore::in_memory_and_its_disk().0
    }

    pub fn in_memory_and_its_disk() -> (WatchedCore, TestDisk) {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(A_PATH, VERSION_A);
        let core = WatchedCore::over(workspace, announced, Protocol::in_memory);
        (core, disk)
    }

    /// A core over `workspace`, with the protocol that `protocol_over` builds.
    pub fn over(
        workspace: Workspace,
        announced: Announced,
        protocol_over: impl FnOnce(
            Arc<Workspace>,
            Arc<Agents>,
            Arc<Documents>,
            Arc<Definitions>,
            Arc<Review>,
            Arc<Tasks>,
        ) -> Protocol,
    ) -> WatchedCore {
        let workspace = Arc::new(workspace);
        let clock = Arc::new(FixedClock::at(std::time::SystemTime::UNIX_EPOCH));
        let (agents, programs) = Agents::in_memory_with_programs(clock);
        let agents = Arc::new(agents);
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let definitions = definitions_over(&workspace);
        let review = review_over(&workspace, &agents, &documents);
        let tasks = tasks_over(&agents, &documents);
        WatchedCore {
            protocol: protocol_over(
                Arc::clone(&workspace),
                Arc::clone(&agents),
                Arc::clone(&documents),
                Arc::clone(&definitions),
                Arc::clone(&review),
                Arc::clone(&tasks),
            ),
            workspace,
            agents,
            programs,
            tasks,
            definitions,
            documents,
            review,
            announced,
        }
    }

    /// Runs `test` while the core serves on another thread, then stops it, dropping unsaved edits.
    /// It is stopped also when `test` panics, so a failed test does not wait for ever.
    pub fn while_serving<T>(&self, test: impl FnOnce() -> T) -> T {
        let listening = listen(&self.protocol).unwrap();
        std::thread::scope(|scope| {
            let serving = scope.spawn(|| serve(&self.protocol, listening));
            let outcome = {
                let _stopped = StoppedAtTheEnd(&self.protocol);
                test()
            };
            assert_eq!(serving.join().unwrap(), Ok(()));
            outcome
        })
    }

    /// Runs `test` while another thread passes on what is announced, as soon as it is.
    pub fn while_passing_on<T>(&self, test: impl FnOnce() -> T) -> T {
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while let Some(Heard { events, .. }) = self.announced.wait() {
                    self.pass_these_on(&events);
                }
            });
            let _ended = EndedAtTheEnd(&self.announced);
            test()
        })
    }

    /// Passes on what was announced and not passed on yet.
    pub fn pass_on(&self) {
        self.pass_these_on(&self.announced.take());
    }

    fn pass_these_on(&self, events: &[Event]) {
        follow_changes(&self.documents, events);
        pass_told_on(&self.protocol);
        let files = review_the_changes(&self.review, events);
        tell_to_review(&self.protocol, &files);
        changes_were_followed(&self.tasks, self.announced.taken_up_to());
    }

    /// A connection that watches `document`, with the reply to its `Watch` read.
    pub fn watching(&self, document: &str) -> Watched {
        let watched = watch(&self.protocol, document).unwrap();
        let first = next(&watched);
        assert!(
            matches!(first, Message::Reply(Reply::Ok(Answer::Document(_)))),
            "{first:?}"
        );
        watched
    }

    /// Adds the whole of version A to `document`, which must be open.
    pub fn add_version_a(&self, document: &str) -> WireBlock {
        match send(&self.protocol, &self.adding_version_a(document)) {
            Ok(Reply::Ok(Answer::BlockAdded { block, .. })) => block,
            other => panic!("expected the block, got {other:?}"),
        }
    }

    /// The request to add the whole of version A to `document`.
    pub fn adding_version_a(&self, document: &str) -> Request {
        Request::AddBlock {
            document: document.to_string(),
            file: A_PATH.to_string(),
            node: Some(self.whole_file()),
            at: None,
            place: WirePlace::Bottom,
        }
    }

    /// Makes the whole file of version A a block of `main` with `role`. No request on the wire does that yet.
    pub fn make_version_a(&self, role: Role) {
        let add = AddBlockRequest {
            document: DocumentName::main(),
            file: FilePath::new(A_PATH).unwrap(),
            node: None,
            at: None,
            place: Place::Bottom,
        };
        let made_by = MadeBy::ThePerson;
        make_block(
            &self.documents,
            &MakeBlockRequest {
                add,
                role,
                made_by,
                inside: BlocksInside::GoAway,
            },
        )
        .unwrap();
    }

    /// Gives a block of `main` another role. The caller passes on what is told.
    pub fn set_role(&self, block: u64, role: Role) {
        let request = SetRoleRequest {
            document: DocumentName::main(),
            block: BlockNumber(block),
            kind: role.kind,
        };
        set_role(&self.documents, &request).unwrap();
    }

    /// An agent shows the whole of `file` at the bottom of `main`, as its tool does. Nothing passes that on yet.
    pub fn agent_shows(&self, agent: &AgentNamed, file: &str, why: &str) {
        let request = AddBlocksRequest {
            document: DocumentName::main(),
            agent: agent.clone(),
            blocks: vec![block_to_add(file, None, why)],
            place: Place::Bottom,
        };
        let answers = add_blocks(&self.documents, &request).unwrap();
        assert!(matches!(answers[..], [AddedOrNot::Added(_)]), "{answers:?}");
    }

    /// An agent asks for `block` to be taken out of `main`. Nothing passes that on yet.
    pub fn agent_takes_out(&self, block: u64) -> Vec<RemovedOrNot> {
        let request = RemoveBlocksRequest {
            document: DocumentName::main(),
            agent: first_agent(),
            blocks: vec![BlockNumber(block)],
        };
        remove_blocks(&self.documents, &request).unwrap()
    }

    fn whole_file(&self) -> WireNode {
        let nodes = Request::Nodes {
            file: A_PATH.to_string(),
            kind: None,
            lines: Some((1, 1)),
        };
        match send(&self.protocol, &nodes) {
            Ok(Reply::Ok(Answer::Nodes(lines))) => lines[0].node.clone(),
            other => panic!("expected the nodes, got {other:?}"),
        }
    }
}

/// Stops the core when it is dropped.
struct StoppedAtTheEnd<'a>(&'a Protocol);

impl Drop for StoppedAtTheEnd<'_> {
    fn drop(&mut self) {
        let _ = send(self.0, &Request::Stop { discard: true });
    }
}

/// Ends the announcements when it is dropped, and so the thread that passes them on.
struct EndedAtTheEnd<'a>(&'a Announced);

impl Drop for EndedAtTheEnd<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// The next message on `watched`. One that does not come fails the test after 10 seconds, rather
/// than leaving it waiting for ever.
pub fn next(watched: &Watched) -> Message {
    let soon = Instant::now() + Duration::from_secs(10);
    match next_message(watched, Some(soon)) {
        Ok(Some(message)) => message,
        other => panic!("expected a message, got {other:?}"),
    }
}

/// The next `count` messages on `watched`, in order.
pub fn next_ones(watched: &Watched, count: usize) -> Vec<Message> {
    (0..count).map(|_| next(watched)).collect()
}

/// Everything that is left to read on `watched` until the core has closed it.
pub fn all_until_closed(watched: &Watched) -> Vec<Message> {
    let soon = Instant::now() + Duration::from_secs(10);
    std::iter::from_fn(|| match next_message(watched, Some(soon)) {
        Ok(Some(message)) => Some(message),
        Err(LinkError::NoCore) => None,
        other => panic!("expected a message or the end, got {other:?}"),
    })
    .collect()
}

/// `text` typed at the byte `at` of `block`, as `block` was read, in a new group.
pub fn typed_at(block: &WireBlock, at: usize, text: &str) -> Request {
    Request::TypeInBlocks {
        document: "main".to_string(),
        edits: vec![WireBlockEdit {
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            range: (at, at),
            text: text.to_string(),
        }],
        group: None,
    }
}

/// What a message is, and the number of the change it is about: `typed 1`, `pushed 1` or `saved`.
/// Any other message fails the test.
pub fn summary(message: &Message) -> String {
    match message {
        Message::Reply(Reply::Ok(Answer::Typed { made, .. })) => {
            format!("typed {}", made[0].number)
        }
        Message::Push(Push::BlockChanged { change, .. }) => format!("pushed {}", change.number),
        Message::Push(Push::FileSaved { .. }) => "saved".to_string(),
        other => panic!("expected a reply to typing or a push, got {other:?}"),
    }
}

/// Types 200 edits on one connection, one after another, while another thread passes on what is
/// announced, and gives what the connection read, in order, until the push of the last edit.
pub fn read_while_typing_200_edits(core: &WatchedCore) -> Vec<String> {
    let block = core.add_version_a("main");
    let typing = core.watching("main");
    let mut read = Vec::new();
    let mut read_until = |wanted: String| {
        while !read.contains(&wanted) {
            read.push(summary(&next(&typing)));
        }
    };
    core.while_passing_on(|| {
        for number in 1..=200 {
            ask(&typing, &typed_at(&block, 1037, "(")).unwrap();
            read_until(format!("typed {number}"));
        }
        read_until("pushed 200".to_string());
    });
    read
}

/// Checks what `read_while_typing_200_edits` gave: each reply once and each push once, both in
/// order, and each reply before the push of its own change.
pub fn assert_each_reply_came_before_its_push(read: &[String]) {
    let all_of = |what: &str| -> Vec<&String> {
        read.iter().filter(|line| line.starts_with(what)).collect()
    };
    let in_order = |what: &str| -> Vec<String> {
        (1..=200).map(|number| format!("{what} {number}")).collect()
    };
    assert_eq!(
        all_of("typed"),
        in_order("typed").iter().collect::<Vec<_>>()
    );
    assert_eq!(
        all_of("pushed"),
        in_order("pushed").iter().collect::<Vec<_>>()
    );
    let place_of = |line: String| read.iter().position(|read| *read == line);
    for number in 1..=200 {
        assert!(
            place_of(format!("typed {number}")) < place_of(format!("pushed {number}")),
            "the push of change {number} came before its reply"
        );
    }
}

/// Has the core close its watchers with one push in line, watches again, and checks that the first
/// connection gives that push and then the end, and that the second is told of what comes after.
pub fn assert_closed_watchers_can_watch_again(core: &WatchedCore) {
    let (from_the_closed, again) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let closed = core.watching("main");
        send(&core.protocol, &typed_at(&block, 1037, "(")).unwrap();
        core.pass_on();
        close_watching(&core.protocol);
        let from_the_closed = all_until_closed(&closed);

        let again = core.watching("main");
        send(&core.protocol, &typed_at(&block, 1037, ")")).unwrap();
        core.pass_on();
        (from_the_closed, next(&again))
    });

    let from_the_closed: Vec<_> = from_the_closed.iter().map(summary).collect();
    assert_eq!(from_the_closed, ["pushed 1"]);
    assert_eq!(summary(&again), "pushed 2");
}

/// Has one of two clients that watch add version A, and checks that both are told of the list with the
/// block in it, and that the one which added it reads its reply first.
pub fn assert_an_added_block_reaches_every_watcher(core: &WatchedCore) {
    let (added, told) = core.while_serving(|| {
        let [adding, other] = [core.watching("main"), core.watching("main")];
        ask(&adding, &core.adding_version_a("main")).unwrap();
        (next(&adding), [next(&adding), next(&other)])
    });

    let Message::Reply(Reply::Ok(Answer::BlockAdded { block, .. })) = added else {
        panic!("expected the reply before the push, got {added:?}");
    };
    let changed = Message::Push(Push::BlocksChanged {
        document: "main".to_string(),
        list: 1,
        order: vec![1],
        blocks: vec![block],
        by: None,
    });
    assert_eq!(told, [changed.clone(), changed]);
}

/// Has a client close its own connection while another of its threads waits for a message there, and
/// checks that the thread gets the end, that nothing more can be asked, and that the core still answers.
pub fn assert_a_client_can_close_its_connection(core: &WatchedCore) {
    let (waited, asked, again) = core.while_serving(|| {
        let closed = core.watching("main");
        let waited = std::thread::scope(|scope| {
            let waiting = scope.spawn(|| next_message(&closed, None));
            close_watched(&closed);
            waiting.join().unwrap()
        });
        let document_text = Request::DocumentText {
            document: "main".to_string(),
        };
        let asked = ask(&closed, &document_text);
        (waited, asked, send(&core.protocol, &document_text))
    });

    assert_eq!(waited, Err(LinkError::NoCore));
    assert_eq!(asked, Err(LinkError::NoCore));
    assert!(matches!(again, Ok(Reply::Ok(Answer::Document(_)))));
}

/// Has a client that watches say where its cursor is, and checks that this holds for its connection: no agent takes the
/// block out, nor any before the client has said it, until the connection has ended.
pub fn assert_a_connection_holds_the_block_of_its_cursor(core: &WatchedCore) {
    let refused = |refusal| [RemovedOrNot::Refused(refusal)];
    let block = BlockNumber(1);
    core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        let not_known = refused(DocumentsRefusal::CursorNotKnown { block });
        assert_eq!(core.agent_takes_out(1), not_known);

        ask(&watched, &cursor_in(Some(1))).unwrap();

        assert_eq!(
            next(&watched),
            Message::Reply(Reply::Ok(Answer::CursorNoted))
        );
        let person_is_in = refused(DocumentsRefusal::PersonIsIn { block });
        assert_eq!(core.agent_takes_out(1), person_is_in);
    });

    let answers = core.agent_takes_out(1);

    assert!(
        matches!(answers[..], [RemovedOrNot::Removed { .. }]),
        "{answers:?}"
    );
}

/// The request that says which block of `main` the cursor is in.
pub fn cursor_in(block: Option<u64>) -> Request {
    Request::CursorIn {
        document: "main".to_string(),
        block,
    }
}

/// `count` events for the document `main`, each a change of block 1 with 1 KiB of text, with the
/// numbers from 1 up.
pub fn changes_of_1_kib(count: usize) -> Vec<DocumentEvent> {
    let version = Text::new(VERSION_A).version();
    std::iter::successors(Some(ChangeNumber::FIRST), |number| Some(number.next()))
        .take(count)
        .map(|number| DocumentEvent::BlockChanged {
            document: DocumentName::new("main").unwrap(),
            change: BlockChange {
                block: BlockNumber(1),
                number,
                old: version,
                new: version,
                finding: FindingNumber(0),
                author: Author::Person,
                edits: vec![BlockEdit {
                    range: 0..0,
                    text: "x".repeat(1024),
                }],
                lines: (1, 1),
            },
        })
        .collect()
}
