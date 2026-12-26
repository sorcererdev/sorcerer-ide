//! The opening exchange: the view takes the document its link watches, and adds the file it is
//! to show at the top when the document has no block of it. Everything is in memory over version
//! A of `fixed_clock.rs`, served on a thread of its own.

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sorcerer_ide::documents::{DocumentEvent, DocumentName};
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::protocol::commands::push::push;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Message, Push, Reply, Request, WireBlock, WireBlockEdit, WireEdit, WirePlace,
};
use sorcerer_ide::workspace::{Author, FilePath};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::find_core::{Standing, path_from_the_root};
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::{A_PATH, Desk, SYSTEM_CLOCK_PATH, TestCore, VERSION_A};

/// How long a test waits for any one reply before it fails: far longer than an answer in memory
/// takes, so it never decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

fn opening(show: Option<&str>) -> View {
    View::opening(
        show.map(str::to_string),
        Box::new(NoColours),
        default_mapping(),
    )
}

/// A view that has settled on `link`, showing `show`.
fn settled(show: Option<&str>, link: &dyn CoreLink) -> View {
    let mut view = opening(show);
    settle(&mut view, link, WAIT).unwrap();
    view
}

fn next_message(link: &dyn CoreLink) -> Message {
    link.next(Some(Instant::now() + WAIT)).unwrap().unwrap()
}

/// What the core tells those who watch `main` when version A is saved.
fn version_a_saved() -> DocumentEvent {
    DocumentEvent::FileSaved {
        document: DocumentName::new("main").unwrap(),
        file: FilePath::new(A_PATH).unwrap(),
        version: Text::new(VERSION_A).version(),
        author: Author::Person,
    }
}

/// `text` typed at the byte `at` of `block`, as `block` was read.
fn typed_at(block: &WireBlock, at: usize, text: &str) -> Request {
    Request::TypeInBlocks {
        document: "main".to_string(),
        edits: vec![WireBlockEdit {
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            range: (at, at),
            text: text.to_string(),
        }],
        group: None,
    }
}

/// What each message is: `the document`, `the nodes`, `the block` or `a push`.
fn kinds_of(messages: &[Message]) -> Vec<&'static str> {
    let kind_of = |message: &Message| match message {
        Message::Push(_) => "a push",
        Message::Reply(Reply::Ok(Answer::Document(_))) => "the document",
        Message::Reply(Reply::Ok(Answer::Nodes(_))) => "the nodes",
        Message::Reply(Reply::Ok(Answer::BlockAdded { .. })) => "the block",
        other => panic!("no message of the opening: {other:?}"),
    };
    messages.iter().map(kind_of).collect()
}

#[test]
fn a_file_to_show_is_added_at_the_top_of_an_empty_document() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();

    let view = settled(Some(A_PATH), &link);

    assert_eq!(view.blocks().len(), 1);
    assert_eq!(view.blocks()[0].kind, "file");
    assert_eq!(view.blocks()[0].text, VERSION_A);
    assert_eq!(view.status(), "main  1 block");
    let seen = link.requests_seen();
    assert!(
        matches!(
            seen.as_slice(),
            [
                Request::Watch { .. },
                Request::Nodes { kind: Some(kind), .. },
                Request::AddBlock { place: WirePlace::Top, .. },
            ] if kind == "file"
        ),
        "the core saw {seen:?}"
    );
}

#[test]
fn a_file_the_document_shows_already_is_not_added_again() {
    let core = TestCore::with_version_a();
    settled(Some(A_PATH), &core.watching_main());
    let link = core.watching_main();

    let view = settled(Some(A_PATH), &link);

    assert_eq!(view.blocks().len(), 1);
    let seen = link.requests_seen();
    assert!(
        !seen
            .iter()
            .any(|request| matches!(request, Request::AddBlock { .. })),
        "the core saw {seen:?}"
    );
}

#[test]
fn with_nothing_to_show_an_empty_document_stays_empty() {
    let core = TestCore::with_version_a();

    let view = settled(None, &core.watching_main());

    assert!(view.blocks().is_empty());
    assert!(view.settled());
    assert_eq!(view.status(), "main  no blocks");
}

#[test]
fn the_file_shown_last_is_first() {
    let core = TestCore::with_version_a();
    settled(Some(A_PATH), &core.watching_main());

    let view = settled(Some(SYSTEM_CLOCK_PATH), &core.watching_main());

    let files: Vec<&str> = view
        .blocks()
        .iter()
        .map(|block| block.file.as_str())
        .collect();
    assert_eq!(files, [SYSTEM_CLOCK_PATH, A_PATH]);
    assert_eq!(view.status(), "main  2 blocks");
}

#[test]
fn a_file_that_is_not_there_shows_the_cores_refusal() {
    let core = TestCore::with_version_a();
    let refusal = core.refusal_of_the_file("src/nothing.rs");

    let view = settled(Some("src/nothing.rs"), &core.watching_main());

    assert_eq!(refusal.reason, "no_such_file");
    assert!(view.settled());
    assert!(view.blocks().is_empty());
    assert_eq!(view.status(), refusal.text);
}

#[test]
fn a_file_that_is_not_utf8_shows_the_cores_refusal() {
    let core = TestCore::with_version_a();
    core.disk
        .write_bytes("src/garbled.rs", &[0x66, 0x6e, 0xff, 0xfe]);
    let refusal = core.refusal_of_the_file("src/garbled.rs");

    let view = settled(Some("src/garbled.rs"), &core.watching_main());

    assert_eq!(refusal.reason, "not_utf8");
    assert!(view.settled());
    assert!(view.blocks().is_empty());
    assert_eq!(view.status(), refusal.text);
}

#[test]
fn one_request_is_in_flight_at_a_time() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    let mut view = opening(Some(A_PATH));

    // The link has sent `Watch` itself: the view waits for the document.
    assert_eq!(view.next_request(), None);
    assert!(!view.settled());
    view.take(Input::FromCore(next_message(&link)));

    let nodes = view.next_request().unwrap();
    assert!(matches!(nodes, Request::Nodes { .. }), "{nodes:?}");
    assert_eq!(view.next_request(), None);
    link.ask(&nodes).unwrap();
    view.take(Input::FromCore(next_message(&link)));

    let add = view.next_request().unwrap();
    assert!(matches!(add, Request::AddBlock { .. }), "{add:?}");
    assert_eq!(view.next_request(), None);
    assert!(!view.settled());
    link.ask(&add).unwrap();
    view.take(Input::FromCore(next_message(&link)));

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
    assert_eq!(view.blocks().len(), 1);
}

#[test]
fn a_push_comes_over_the_in_process_link() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    let view = settled(Some(A_PATH), &link);

    let typed = send(&core.protocol, &typed_at(&view.blocks()[0], 1037, "(")).unwrap();

    assert!(
        matches!(typed, Reply::Ok(Answer::Typed { .. })),
        "{typed:?}"
    );
    let message = next_message(&link);
    let Message::Push(Push::BlockChanged { document, change }) = &message else {
        panic!("not a change of a block: {message:?}");
    };
    assert_eq!(document, "main");
    assert_eq!(change.number, 1);
    let typed_after_time = WireEdit {
        range: (1037, 1037),
        text: "(".to_string(),
    };
    assert_eq!(change.edits, [typed_after_time]);
}

#[test]
fn settling_takes_a_push_between_two_replies() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();

    // The core has answered the link's `Watch`, and no other request has been sent.
    push(&core.protocol, vec![version_a_saved()]);
    let view = settled(Some(A_PATH), &link);

    assert_eq!(
        kinds_of(&link.messages_given()),
        ["the document", "a push", "the nodes", "the block"]
    );
    assert!(view.settled());
    assert_eq!(view.blocks().len(), 1);
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn a_desk_holds_a_reply_back_until_it_is_let_come() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    let mut view = opening(Some(A_PATH));
    view.take(Input::FromCore(next_message(&link)));
    let mut desk = Desk { view, link, core };

    desk.press_with_the_reply_held("j k");

    let seen = desk.link.requests_seen();
    assert!(
        matches!(
            seen.as_slice(),
            [Request::Watch { .. }, Request::Nodes { .. }]
        ),
        "the core saw {seen:?}"
    );
    assert!(!desk.view.settled());

    desk.let_the_reply_come();

    assert!(desk.view.settled());
    assert_eq!(desk.text(), VERSION_A);
}

#[test]
fn a_desk_takes_the_push_of_an_agents_change() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
    desk.take_pushes_up_to(1);

    let given = desk.link.messages_given();
    let Some(Message::Push(Push::BlockChanged { change, .. })) = given.last() else {
        panic!("the last message is no change of a block: {given:?}");
    };
    assert_eq!(change.number, 1);
    assert_eq!(change.author, "session 1");
    // It has come already, so this waits for nothing.
    desk.take_pushes_up_to(1);
    assert_eq!(desk.link.messages_given(), given);
}

#[test]
fn settling_on_a_core_that_has_stopped_says_there_is_no_core() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    drop(core.core);
    let mut view = opening(Some(A_PATH));

    assert_eq!(settle(&mut view, &link, WAIT), Err(LinkError::NoCore));
}

/// The window reads its link while it opens and never after. So what the core pushes piles up, and the
/// core closes the connection. The view has all it shows, and asks nothing more.
#[test]
fn a_view_that_reads_no_pushes_goes_on_when_the_core_closes_its_connection() {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    let saved = version_a_saved();
    push(&core.protocol, vec![saved.clone(); 3]);
    let mut view = settled(Some(A_PATH), &link);
    view.take(Input::Resize { rows: 20 });

    push(&core.protocol, vec![saved; 10_001]);
    // The core takes one thing at a time: once another view has opened, every push is made.
    let another = settled(None, &core.watching_main());
    let read_later = link.next(Some(Instant::now() + WAIT));
    view.take(Input::Wheel { rows: 3 });

    assert_eq!(read_later, Err(LinkError::NoCore));
    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, VERSION_A);
    let frame = view.frame();
    assert!(matches!(frame.rows[0], Row::Line { line: 3, .. }));
    assert_eq!(frame.status, "main  1 block");
    assert_eq!(another.blocks(), view.blocks());
}

#[test]
fn a_path_typed_in_a_folder_is_read_from_that_folder() {
    let standing = Standing {
        root: PathBuf::from("/work/sorcerer-ide"),
        repository: "sorcerer-ide".to_string(),
    };
    let here = Path::new("/work/sorcerer-ide/src/platform");

    let file = path_from_the_root(&standing, here, "adapters/fixed_clock.rs");

    assert_eq!(file, "src/platform/adapters/fixed_clock.rs");
}

#[cfg(unix)]
#[test]
fn a_socket_link_with_no_core_serving_says_there_is_no_core() {
    use sorcerer_ide_view::link::socket_core_link::SocketCoreLink;

    let dir = tempfile::TempDir::new().unwrap();
    let sockets = dir.path().join("s");

    let watching = SocketCoreLink::watching_in_folder(&sockets, dir.path(), "main");

    assert_eq!(watching.err(), Some(LinkError::NoCore));
}
