//! Files changed on the disk by another program, and told of as a watcher of the folder would: what
//! reaches a link that watches, and that a core still ends. Here the core in this process passes the
//! events on, with the function it has for that.

mod support;

use std::sync::mpsc::channel;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WirePlace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::{Author, FilePath};
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core::InProcessCore;
use support::core::parts_over_version_a;
use support::recording_link::WAIT;
use support::{
    A_PATH, RecordingLink, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, VERSION_A, typed_at,
};

/// Version D, which another program leaves on the disk: version A with `at`'s argument renamed.
fn version_d() -> String {
    let at_in_a = "pub fn at(time: SystemTime) -> Self {\n        Self { time }";
    let at_in_d = "pub fn at(instant: SystemTime) -> Self {\n        Self { time: instant }";
    VERSION_A
        .replacen("always says `time`", "always says `instant`", 1)
        .replacen(at_in_a, at_in_d, 1)
}

/// Adds the whole of `file` at the bottom of `main`, as another client does. Only who watches by then is
/// told of it.
fn add_block_of(protocol: &Protocol, file: &str) -> WireBlock {
    let files_own_node = Request::Nodes {
        file: file.to_string(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let Reply::Ok(Answer::Nodes(nodes)) = answer(protocol, files_own_node) else {
        panic!("expected the file's own node");
    };
    let add = Request::AddBlock {
        document: "main".to_string(),
        file: file.to_string(),
        node: Some(nodes[0].node.clone()),
        at: None,
        place: WirePlace::Bottom,
    };
    match answer(protocol, add) {
        Reply::Ok(Answer::BlockAdded { block, .. }) => block,
        other => panic!("expected the block, got {other:?}"),
    }
}

/// Puts `text` at `file` on the disk and tells the core of it, as a watcher does.
fn changed_by_another_program(core: &TestCore, file: &str, text: &str) {
    core.disk.write(file, text);
    core.disk.tell_something_changed();
}

/// A link that watches `main`, with the document already read.
fn watching_with_the_document_read(core: &TestCore) -> RecordingLink {
    let link = core.watching_main();
    assert!(matches!(link.next_soon(), Message::Reply(_)));
    link
}

/// Reads `link` until it has given `count` pushes, and says what each told, such as
/// `block 1 changed by disk`. Replies are passed over.
fn next_pushes(link: &RecordingLink, count: usize) -> Vec<String> {
    std::iter::repeat_with(|| link.next_soon())
        .filter_map(|message| match message {
            Message::Push(push) => Some(said(&push)),
            Message::Reply(Reply::Ok(_)) => None,
            Message::Reply(Reply::Refused(refusal)) => panic!("refused: {refusal:?}"),
        })
        .take(count)
        .collect()
}

fn said(push: &Push) -> String {
    match push {
        Push::BlockChanged { change, .. } => {
            format!("block {} changed by {}", change.block, change.author)
        }
        Push::FileSaved { file, author, .. } => format!("{file} saved by {author}"),
        Push::BlockLost { block, .. } => format!("block {block} lost"),
        Push::BlocksChanged { order, .. } => format!("the blocks are {order:?}"),
        Push::ToReview { file, lines, .. } => format!("to review in {file}: {lines:?}"),
        Push::Tasks { working, .. } => format!("{working} tasks at work"),
        Push::Progress { tasks } => format!("news of {} tasks at work", tasks.len()),
        Push::ListRead { what } => format!("the list of the {what:?} was read"),
    }
}

#[test]
fn a_checkout_reaches_a_watching_window() {
    let core = TestCore::with_version_a();
    add_block_of(&core.protocol, A_PATH);
    let link = watching_with_the_document_read(&core);

    changed_by_another_program(&core, A_PATH, &version_d());

    let Message::Push(Push::BlockChanged { change, .. }) = link.next_soon() else {
        panic!("expected the push of a change");
    };
    assert_eq!((change.block, change.number), (1, 1));
    assert_eq!(change.author, "disk");
    assert!(change.new.starts_with("9ae981a5"), "{}", change.new);
}

#[test]
fn a_removed_file_reaches_a_watching_window() {
    let core = TestCore::with_version_a();
    add_block_of(&core.protocol, A_PATH);
    let link = watching_with_the_document_read(&core);

    core.disk.delete(A_PATH);
    core.disk.tell_something_changed();

    assert_eq!(next_pushes(&link, 1), ["block 1 lost"]);
}

/// The core is told once and looks at one file in a turn, in the order of the paths: it has to go on by
/// itself to the files that still wait.
#[test]
fn every_file_of_a_checkout_reaches_a_watching_window() {
    let core = TestCore::with_version_a();
    let files: Vec<String> = (1..=10).map(|number| format!("src/f{number}.rs")).collect();
    for file in &files {
        core.disk.write(file, SYSTEM_CLOCK);
        add_block_of(&core.protocol, file);
    }
    let link = watching_with_the_document_read(&core);

    for file in &files {
        core.disk.write(file, VERSION_A);
    }
    core.disk.tell_something_changed();

    // `src/f10.rs` comes before `src/f2.rs`. Each file has another first line then, so each block has
    // another label.
    let in_path_order: Vec<String> = [1, 10, 2, 3, 4, 5, 6, 7, 8, 9]
        .into_iter()
        .flat_map(|block| {
            [
                format!("block {block} changed by disk"),
                "the blocks are [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]".to_string(),
            ]
        })
        .collect();
    assert_eq!(next_pushes(&link, 20), in_path_order);
}

/// A watcher tells of the core's own save too. The core looks at that file before it looks at the
/// second one, so once the second one's change is pushed, the look at the first pushed nothing.
#[test]
fn our_own_save_told_as_a_change_on_disk_is_only_a_save() {
    let core = TestCore::with_version_a();
    let block = add_block_of(&core.protocol, A_PATH);
    add_block_of(&core.protocol, SYSTEM_CLOCK_PATH);
    let link = watching_with_the_document_read(&core);
    link.ask(&typed_at(&block, 0, "// note\n")).unwrap();
    // The first line of the whole file is its label, and that is another one now.
    assert_eq!(
        next_pushes(&link, 2),
        ["block 1 changed by person", "the blocks are [1, 2]"]
    );

    let save = Request::SaveDocument {
        document: "main".to_string(),
    };
    assert!(matches!(
        answer(&core.protocol, save),
        Reply::Ok(Answer::DocumentSaved { .. })
    ));
    core.disk.tell_something_changed();
    changed_by_another_program(&core, SYSTEM_CLOCK_PATH, VERSION_A);

    assert_eq!(
        next_pushes(&link, 2),
        [
            format!("{A_PATH} saved by person"),
            "block 2 changed by disk".to_string()
        ]
    );
}

/// The announcements are ended before the core's threads start, with two files to look at. The core is to
/// end all the same, and not wait until it has looked at both. How many it has looked at by then is
/// not certain, and not checked.
#[test]
fn a_core_ends_while_changed_files_still_wait() {
    let (parts, disk, _, _) = parts_over_version_a();
    for file in ["src/one.rs", "src/two.rs"] {
        make_file(&parts.workspace, file);
    }
    disk.tell_something_changed();
    parts.announced.end();
    let core = InProcessCore::serving(parts).unwrap();

    let (tell_ended, ended) = channel();
    std::thread::spawn(move || {
        drop(core);
        tell_ended.send(()).unwrap();
    });

    assert_eq!(ended.recv_timeout(WAIT), Ok(()), "the core did not end");
}

/// A person makes `file`, which is then open.
fn make_file(workspace: &Workspace, file: &str) {
    let request = CreateFileRequest {
        file: FilePath::new(file).unwrap(),
        text: "fn a() {}\n".to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request).unwrap();
}
