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
    Answer, LinkError, Message, Push, Reply, Request, WireBlock, WireEdit, WirePlace,
};
use sorcerer_ide::workspace::{Author, FilePath};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::find_core::{Standing, path_from_the_root};
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::asked::edits_in;
use support::{
    A_PATH, SYSTEM_CLOCK_PATH, TestCore, VERSION_A, block, document, lost_block, press, typed_at,
};

/// How long a test waits for any one reply before it fails: far longer than an answer in memory
/// takes, so it never decides a test that passes.
const WAIT: Duration = Duration::from_secs(10);

fn opening(show: Option<&str>) -> View {
    View::opening(
        show.map(str::to_string),
        Box::new(NoColors),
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

/// What each message is: `the document`, `the nodes`, `the block` or `a push`.
fn kinds_of(messages: &[Message]) -> Vec<&'static str> {
    let kind_of = |message: &Message| match message {
        Message::Push(_) => "a push",
        Message::Reply(Reply::Ok(Answer::Document(_))) => "the document",
        Message::Reply(Reply::Ok(Answer::Nodes(_))) => "the nodes",
        Message::Reply(Reply::Ok(Answer::BlockAdded { .. })) => "the block",
        Message::Reply(Reply::Ok(Answer::CursorNoted)) => "the note of the cursor",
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
                Request::DocumentText { .. },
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

/// The document has the system clock's file at the top and, below it, the function `now` of version A.
#[test]
fn a_window_started_on_a_file_that_has_a_block_adds_nothing_and_goes_to_it() {
    let core = TestCore::with_version_a();
    settled(Some(SYSTEM_CLOCK_PATH), &core.watching_main());
    core.add_at_the_bottom(A_PATH, "fn now(&self) -> SystemTime {");
    let link = core.watching_main();

    let mut view = settled(Some(A_PATH), &link);
    view.take(Input::Resize { rows: 3 });

    assert_eq!(link.requests_seen().len(), 1, "only `Watch`");
    assert_eq!(view.blocks().len(), 2);
    let now = view.blocks()[1].number;
    assert_eq!(heads(&view), [(now, 4)], "behind the blanks it hides");
    assert!(view.selections()[0].is_empty());
    // The header of the block is the first row of the window, and the cursor is on the next.
    let frame = view.frame();
    let top = Row::Header {
        text: format!("{A_PATH}  lines 35-37"),
        star: None,
        block: now,
        at_work: None,
        brought: None,
        has_the_cursor: true,
    };
    assert_eq!(frame.rows[0], top);
    assert_eq!(frame.cursor.unwrap().row, 1);
    assert_eq!(view.status(), "main  2 blocks");
}

/// One that is lost has no text here, and the cursor goes to the first that has. Where none has, it starts at
/// the top, as with no file to show.
#[test]
fn it_goes_to_the_first_block_of_the_file_that_shows_its_text() {
    let in_b = |block: WireBlock| WireBlock {
        file: "src/b.rs".to_string(),
        ..block
    };
    let lost = in_b(lost_block(2));
    let blocks = [block(1, "one\n"), lost, in_b(block(3, "three\n"))];
    for (blocks, expected) in [(blocks.to_vec(), (3, 0)), (blocks[..2].to_vec(), (1, 0))] {
        let mut view = opening(Some("src/b.rs"));

        view.take(document(blocks));

        assert_eq!(heads(&view), [expected]);
        assert_eq!(view.next_request(), None);
    }
}

/// The keys were pressed for the file the window was started on, and the first connection closed before the
/// document had come.
#[test]
fn keys_pressed_before_the_document_has_come_go_to_the_block_of_the_file() {
    for closes_first in [false, true] {
        let mut view = opening(Some("src/b.rs"));
        if closes_first {
            view.take(Input::LinkClosed);
            view.take(Input::LinkOpened);
        }
        press(&mut view, "i x");

        let two = WireBlock {
            file: "src/b.rs".to_string(),
            ..block(2, "two\n")
        };
        view.take(document(vec![block(1, "one\n"), two]));

        let edits = view.next_request().and_then(edits_in).unwrap();
        assert_eq!((edits[0].block, edits[0].range), (2, (0, 0)));
    }
}

/// The block and the byte of each head.
fn heads(view: &View) -> Vec<(u64, usize)> {
    let heads = view.selections().iter().map(|one| one.head());
    heads.map(|head| (head.block, head.byte)).collect()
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

    // The reply does not say where the block stands among the others, so it is not shown yet.
    assert!(view.blocks().is_empty());
    let read = view.next_request().unwrap();
    assert!(matches!(read, Request::DocumentText { .. }), "{read:?}");
    assert_eq!(view.next_request(), None);
    assert!(!view.settled());
    link.ask(&read).unwrap();
    // The push of the list is before the document, which has the block already.
    let pushed = next_message(&link);
    assert_eq!(kinds_of(std::slice::from_ref(&pushed)), ["a push"]);
    view.take(Input::FromCore(next_message(&link)));

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
    assert_eq!(view.blocks().len(), 1);
    view.take(Input::FromCore(pushed));
    assert_eq!(view.blocks().len(), 1);
    assert_eq!(view.next_request(), None);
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

    // The link's `Watch` is in line before the push, and nothing else has been asked.
    push(&core.protocol, vec![version_a_saved()]);
    let view = settled(Some(A_PATH), &link);

    assert_eq!(
        kinds_of(&link.messages_given()),
        [
            "the document",
            "a push",
            "the nodes",
            "the block",
            "a push",
            "the document",
            "the note of the cursor"
        ]
    );
    assert!(view.settled());
    assert_eq!(view.blocks().len(), 1);
    assert_eq!(view.status(), "main  1 block");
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
    assert!(matches!(frame.rows[1], Row::Line { line: 4, .. }));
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
