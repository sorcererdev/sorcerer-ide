//! Saving in `workspace` (§5.3, §5.5): `save_file` writes the held text and checks the disk
//! first, `discard_edits` takes the disk's text, `unsaved_files` says what is unsaved and
//! whether the disk moved, and `close_workspace` refuses while anything is unsaved.

mod support;

use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{
    Author, Event, FilePath, NodeLine, ReadAgain, Refusal, SessionNumber,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, VERSION_D, held};

const B_PATH: &str = "src/b.rs";
const B_TEXT: &str = "fn b() {}\n";

fn workspace_with_version_a() -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    (workspace, disk)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn all_nodes(workspace: &Workspace, path: &str) -> Vec<NodeLine> {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request).unwrap()
}

fn id_at(workspace: &Workspace, path: &str, position: u32) -> NodeId {
    all_nodes(workspace, path)[position as usize].id
}

/// The text of the whole file as the workspace holds it, read as node 0.
fn held_text(workspace: &Workspace, path: &str) -> String {
    let request = ReadNodeRequest {
        file: file(path),
        node: held(id_at(workspace, path, 0)),
    };
    read_node(workspace, &request).unwrap().text
}

fn replace(workspace: &Workspace, path: &str, position: u32, text: &str) -> Replaced {
    let request = ReplaceNodeRequest {
        file: file(path),
        node: held(id_at(workspace, path, position)),
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap()
}

/// `now` of version A replaced with `NOW_COMMENTED`, unsaved.
fn comment_now(workspace: &Workspace) -> Replaced {
    replace(workspace, A_PATH, 106, NOW_COMMENTED)
}

fn save(workspace: &Workspace, path: Option<&str>) -> Result<Vec<Event>, Refusal> {
    let request = SaveFileRequest {
        file: path.map(file),
        author: Author::Person,
    };
    save_file(workspace, &request)
}

fn discard(workspace: &Workspace, path: &str) -> Result<Vec<Event>, Refusal> {
    let request = DiscardEditsRequest {
        file: file(path),
        author: Author::Person,
    };
    discard_edits(workspace, &request)
}

fn close(workspace: &Workspace, unsaved: Unsaved) -> Result<(), Refusal> {
    close_workspace(workspace, &CloseWorkspaceRequest { unsaved })
}

#[test]
fn save_writes_the_new_bytes() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);

    let events = save(&workspace, Some(A_PATH)).unwrap();

    let written = disk.read(A_PATH).unwrap();
    assert_eq!(written.len(), 1_072);
    assert_eq!(written, held_text(&workspace, A_PATH));
    let [Event::FileSaved { file, version, .. }] = events.as_slice() else {
        panic!("not one save: {events:?}");
    };
    assert_eq!(file.as_str(), A_PATH);
    assert_eq!(
        version.to_string(),
        all_nodes(&workspace, A_PATH)[0].id.version.to_string()
    );
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}

#[test]
fn a_query_opens_nothing() {
    let (workspace, disk) = workspace_with_version_a();
    all_nodes(&workspace, A_PATH);
    held_text(&workspace, A_PATH);
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));

    disk.write(A_PATH, &VERSION_D);

    assert_eq!(held_text(&workspace, A_PATH), *VERSION_D);
}

#[test]
fn a_disk_change_is_an_event() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    save(&workspace, Some(A_PATH)).unwrap();
    disk.write(A_PATH, &VERSION_D);

    let replaced = replace(
        &workspace,
        A_PATH,
        75,
        "pub struct FixedClock {\n    // the time given\n    time: SystemTime,\n}",
    );

    let authors: Vec<Author> = replaced
        .events
        .iter()
        .map(|event| match event {
            Event::FileChanged { author, .. } => *author,
            other => panic!("not a change: {other:?}"),
        })
        .collect();
    assert_eq!(authors, [Author::Disk, Author::Person]);
}

#[test]
fn save_refuses_when_the_disk_moved_under_unsaved_edits() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    disk.write(A_PATH, &VERSION_D);

    let refused = save(&workspace, Some(A_PATH));

    assert_eq!(refused, Err(Refusal::ChangedOnDisk { file: file(A_PATH) }));
    assert_eq!(disk.read(A_PATH).as_deref(), Some(VERSION_D.as_str()));
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(A_PATH),
            disk_moved: true
        }])
    );
}

#[test]
fn discard_takes_the_disk() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    disk.write(A_PATH, &VERSION_D);

    let events = discard(&workspace, A_PATH).unwrap();

    assert_eq!(held_text(&workspace, A_PATH), *VERSION_D);
    assert_eq!(authors(&events), [Author::Disk], "another program wrote it");
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}

#[test]
fn discard_of_a_file_that_nobody_wrote_meanwhile_is_by_who_asked() {
    let (workspace, _disk) = workspace_with_version_a();
    comment_now(&workspace);

    let events = discard(&workspace, A_PATH).unwrap();

    assert_eq!(held_text(&workspace, A_PATH), VERSION_A);
    assert_eq!(authors(&events), [Author::Person]);
}

/// An id from before a discard is refused with the reason that is true: another program wrote the file.
#[test]
fn an_id_from_before_a_discard_that_took_in_the_disk_says_that_the_file_changed_outside() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    let before = held(id_at(&workspace, A_PATH, 106));
    disk.write(A_PATH, &VERSION_D);
    discard(&workspace, A_PATH).unwrap();

    let request = ReadNodeRequest {
        file: file(A_PATH),
        node: before,
    };
    let refused = read_node(&workspace, &request);

    let changed_outside = Refusal::ReadAgain(ReadAgain::ChangedOutside);
    assert_eq!(refused, Err(changed_outside));
}

/// The authors of `events`, all of which are changes of a file's text.
fn authors(events: &[Event]) -> Vec<Author> {
    let author_of = |event: &Event| match event {
        Event::FileChanged { author, .. } => *author,
        other => panic!("not a change: {other:?}"),
    };
    events.iter().map(author_of).collect()
}

#[test]
fn discard_of_a_file_that_is_not_open_does_nothing() {
    let (workspace, _disk) = workspace_with_version_a();
    assert_eq!(discard(&workspace, A_PATH), Ok(vec![]));
}

#[test]
fn discard_of_a_file_gone_from_the_disk_closes_it() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    disk.delete(A_PATH);

    let refused = discard(&workspace, A_PATH);

    assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}

#[test]
fn save_all_writes_nothing_if_one_is_refused() {
    let (workspace, disk) = workspace_with_version_a();
    disk.write(B_PATH, B_TEXT);
    comment_now(&workspace);
    replace(&workspace, B_PATH, 1, "fn bb() {}");
    // `src/b.rs` comes first in path order: a save that wrote as it went would write it.
    disk.write(A_PATH, &VERSION_D);

    let refused = save(&workspace, None);

    assert_eq!(refused, Err(Refusal::ChangedOnDisk { file: file(A_PATH) }));
    assert_eq!(disk.read(B_PATH).as_deref(), Some(B_TEXT));
    assert_eq!(unsaved_files(&workspace).unwrap().len(), 2);
}

#[test]
fn save_all_writes_every_unsaved_file() {
    let (workspace, disk) = workspace_with_version_a();
    disk.write(B_PATH, B_TEXT);
    comment_now(&workspace);
    replace(&workspace, B_PATH, 1, "fn bb() {}");

    let events = save(&workspace, None).unwrap();

    assert_eq!(events.len(), 2);
    assert_eq!(disk.read(B_PATH), Some(held_text(&workspace, B_PATH)));
    assert!(disk.read(B_PATH).unwrap().starts_with("fn bb() {}"));
    assert_eq!(disk.read(A_PATH).unwrap().len(), 1_072);
}

#[test]
fn save_of_a_file_with_nothing_unsaved_does_nothing() {
    let (workspace, _disk) = workspace_with_version_a();
    assert_eq!(save(&workspace, Some(A_PATH)), Ok(vec![]));
    all_nodes(&workspace, A_PATH);
    assert_eq!(save(&workspace, Some(A_PATH)), Ok(vec![]));
    assert_eq!(save(&workspace, None), Ok(vec![]));
}

/// A slip in the name is no save that went well.
#[test]
fn save_of_a_file_that_is_nowhere_is_refused() {
    let (workspace, _disk) = workspace_with_version_a();

    let slip = "src/mian.rs";
    let refused = save(&workspace, Some(slip));
    assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(slip) }));

    let refused = save(&workspace, Some("src"));
    assert_eq!(refused, Err(Refusal::a_folder(&file("src"))));
}

/// Saving looks at no text, so a file that is no text is a file with nothing to save.
#[test]
fn save_of_a_file_that_is_not_text_does_nothing() {
    let (workspace, disk) = workspace_with_version_a();
    disk.write_bytes("logo.png", &[0xff, 0xfe]);
    assert_eq!(save(&workspace, Some("logo.png")), Ok(vec![]));
}

#[test]
fn a_file_deleted_with_nothing_unsaved_is_closed() {
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    save(&workspace, Some(A_PATH)).unwrap();
    let whole_file = held(id_at(&workspace, A_PATH, 0));
    disk.delete(A_PATH);
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: whole_file,
        text: "x".to_string(),
        author: Author::Person,
    };

    let refused = replace_node(&workspace, &request);

    assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}

#[test]
fn close_refuses_while_unsaved() {
    let (workspace, _disk) = workspace_with_version_a();
    comment_now(&workspace);

    let refused = close(&workspace, Unsaved::Refuse);

    assert_eq!(
        refused,
        Err(Refusal::Unsaved {
            files: vec![file(A_PATH)]
        })
    );
    assert_eq!(close(&workspace, Unsaved::Discard), Ok(()));
    assert_eq!(unsaved_files(&workspace), Err(Refusal::Closed));
}

#[test]
fn after_close_every_command_and_query_is_refused() {
    let (workspace, disk) = workspace_with_version_a();
    let now = held(id_at(&workspace, A_PATH, 106));
    close(&workspace, Unsaved::Refuse).unwrap();

    let replaced = replace_node(
        &workspace,
        &ReplaceNodeRequest {
            file: file(A_PATH),
            node: now.clone(),
            text: NOW_COMMENTED.to_string(),
            author: Author::Person,
        },
    );

    assert_eq!(replaced, Err(Refusal::Closed));
    assert_eq!(
        Refusal::Closed.text(),
        "the workspace is closed: the core is stopping."
    );
    let listing = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    assert_eq!(nodes(&workspace, &listing), Err(Refusal::Closed));
    let reading = ReadNodeRequest {
        file: file(A_PATH),
        node: now,
    };
    assert_eq!(read_node(&workspace, &reading), Err(Refusal::Closed));
    assert_eq!(save(&workspace, None), Err(Refusal::Closed));
    assert_eq!(discard(&workspace, A_PATH), Err(Refusal::Closed));
    assert_eq!(close(&workspace, Unsaved::Discard), Err(Refusal::Closed));
    assert_eq!(disk.read(A_PATH).unwrap(), VERSION_A);
}

#[test]
fn close_with_nothing_unsaved_succeeds() {
    let (workspace, _disk) = workspace_with_version_a();
    all_nodes(&workspace, A_PATH);
    assert_eq!(close(&workspace, Unsaved::Refuse), Ok(()));
}

#[test]
fn the_disk_holding_the_held_text_is_not_a_move() {
    // R5: another tool saved the same bytes.
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    let held = held_text(&workspace, A_PATH);
    disk.write(A_PATH, &held);

    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    assert_eq!(save(&workspace, Some(A_PATH)), Ok(vec![]));
    assert_eq!(close(&workspace, Unsaved::Refuse), Ok(()));
}

#[test]
fn a_disk_that_is_not_utf8_under_unsaved_edits_counts_as_moved() {
    // R6.
    let (workspace, disk) = workspace_with_version_a();
    comment_now(&workspace);
    disk.write_bytes(A_PATH, &[0xff, 0xfe, 0x00]);

    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(A_PATH),
            disk_moved: true
        }])
    );
    assert_eq!(
        save(&workspace, Some(A_PATH)),
        Err(Refusal::ChangedOnDisk { file: file(A_PATH) })
    );
    // Edits go on working, and nothing is refused as not UTF-8.
    replace(&workspace, A_PATH, 0, VERSION_A);
}

#[test]
fn a_disk_that_is_not_utf8_with_nothing_unsaved_is_refused() {
    let (workspace, disk) = workspace_with_version_a();
    all_nodes(&workspace, A_PATH);
    disk.write_bytes(A_PATH, &[0xff, 0xfe, 0x00]);
    let request = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    assert_eq!(
        nodes(&workspace, &request),
        Err(Refusal::NotUtf8 { file: file(A_PATH) })
    );
}

#[test]
fn a_save_carries_its_author() {
    let (workspace, _disk) = workspace_with_version_a();
    comment_now(&workspace);
    let request = SaveFileRequest {
        file: Some(file(A_PATH)),
        author: Author::Session(SessionNumber::FIRST),
    };

    let events = save_file(&workspace, &request).unwrap();

    let [Event::FileSaved { author, .. }] = events.as_slice() else {
        panic!("not one save: {events:?}");
    };
    assert_eq!(*author, Author::Session(SessionNumber::FIRST));
}

#[test]
fn authors_as_text() {
    let texts: Vec<String> = [
        Author::Person,
        Author::Disk,
        Author::Session(SessionNumber::FIRST),
        Author::Session(SessionNumber::FIRST.next()),
    ]
    .iter()
    .map(Author::to_string)
    .collect();
    assert_eq!(texts, ["person", "disk", "session 1", "session 2"]);
}
