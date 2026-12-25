//! `rename_file` in `workspace` (§5.8): a file gets a new path on the disk at once, never in place
//! of another file; an open file keeps its unsaved edits and the ids its author read; and the disk
//! is touched only when every refusal has been ruled out.

mod support;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{
    Author, Beside, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal, short_id,
};
use support::{AGREE_TEST, CLOCK_A, CLOCK_D, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, held};

const A: &str = "src/a.rs";
const B: &str = "src/b.rs";
const A_TEXT: &str = "fn a() {}\n";
/// The text of `src/a.rs` after an edit.
const EDITED: &str = "fn a() { 1; }\n";
/// The text of a file that is not ours to replace.
const OTHER_TEXT: &str = "fn b() {}\n";

/// Nodes of version A of `tests/clock.rs`, by their position.
const SYSTEM_CLOCK_USE: usize = 36;
const SECOND_TEST: usize = 113;
const THIRD_TEST: usize = 188;

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn workspace_with(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

/// `src/a.rs` on the disk, and open with an unsaved edit.
fn workspace_with_an_unsaved_edit() -> (Workspace, TestDisk) {
    let (workspace, disk) = workspace_with(A, A_TEXT);
    replace_whole(&workspace, A, EDITED);
    (workspace, disk)
}

fn all_nodes(workspace: &Workspace, path: &str) -> Result<Vec<NodeLine>, Refusal> {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request)
}

fn read(workspace: &Workspace, path: &str, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node,
    };
    read_node(workspace, &request)
}

/// The id of the file's own node as it is now, as an author holds it.
fn whole(workspace: &Workspace, path: &str) -> HeldNode {
    held(all_nodes(workspace, path).unwrap()[0].id)
}

/// The whole text as the workspace holds it.
fn text_now(workspace: &Workspace, path: &str) -> String {
    let node = whole(workspace, path);
    read(workspace, path, node).unwrap().text
}

fn replace(workspace: &Workspace, path: &str, node: HeldNode, text: &str) -> Vec<Event> {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap().events
}

fn replace_whole(workspace: &Workspace, path: &str, text: &str) {
    replace(workspace, path, whole(workspace, path), text);
}

fn create(workspace: &Workspace, path: &str, text: &str) {
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request).unwrap();
}

fn delete(workspace: &Workspace, path: &str, node: HeldNode) {
    let request = DeleteNodeRequest {
        file: file(path),
        node,
        author: Author::Person,
    };
    delete_node(workspace, &request).unwrap();
}

fn save(workspace: &Workspace) -> Vec<Event> {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap()
}

fn rename(workspace: &Workspace, from: &str, to: &str) -> Result<Vec<Event>, Refusal> {
    let request = RenameFileRequest {
        file: file(from),
        to: file(to),
        author: Author::Person,
    };
    rename_file(workspace, &request)
}

fn renamed(from: &str, to: &str) -> Event {
    Event::FileRenamed {
        from: file(from),
        to: file(to),
        author: Author::Person,
    }
}

fn no_such_file(path: &str) -> Refusal {
    Refusal::NoSuchFile { file: file(path) }
}

fn already_there(path: &str) -> Refusal {
    Refusal::AlreadyThere { file: file(path) }
}

fn assert_unsaved(workspace: &Workspace, expected: &[(&str, bool)]) {
    let expected = expected
        .iter()
        .map(|&(path, disk_moved)| UnsavedFile {
            file: file(path),
            disk_moved,
        })
        .collect();
    assert_eq!(unsaved_files(workspace), Ok(expected));
}

#[test]
fn step_5_of_the_example() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let version_a = all_nodes(&workspace, CLOCK_PATH).unwrap();
    let insert = InsertNodeRequest {
        file: file(CLOCK_PATH),
        beside: Beside::After(held(version_a[SECOND_TEST].id)),
        text: AGREE_TEST.to_string(),
        author: Author::Person,
    };
    insert_node(&workspace, &insert).unwrap();
    create(&workspace, SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
    for position in [THIRD_TEST, SYSTEM_CLOCK_USE] {
        delete(&workspace, CLOCK_PATH, held(version_a[position].id));
    }
    save(&workspace);

    let events = rename(&workspace, CLOCK_PATH, "tests/fixed_clock.rs");

    assert_eq!(
        events,
        Ok(vec![renamed(CLOCK_PATH, "tests/fixed_clock.rs")])
    );
    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(disk.read("tests/fixed_clock.rs").as_deref(), Some(CLOCK_D));
    let second_test = all_nodes(&workspace, "tests/fixed_clock.rs").unwrap()[103].id;
    assert_eq!(short_id(&second_test), "103@9b0ae4ec.5ba67b5e");
    for id in [second_test, version_a[SECOND_TEST].id] {
        let now = read(&workspace, "tests/fixed_clock.rs", held(id)).unwrap();
        assert_eq!(now.id, second_test);
        assert!(
            now.text
                .starts_with("fn a_clock_can_be_shared_between_threads()")
        );
    }
    assert_eq!(
        all_nodes(&workspace, CLOCK_PATH),
        Err(no_such_file(CLOCK_PATH))
    );
    assert_unsaved(&workspace, &[]);
}

#[test]
fn unsaved_edits_stay_unsaved() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
    assert_unsaved(&workspace, &[(B, false)]);
    assert_eq!(text_now(&workspace, B), EDITED);
    assert_eq!(save(&workspace).len(), 1);
    assert_eq!(disk.read(B).as_deref(), Some(EDITED));
    assert_eq!(disk.read(A), None);
}

#[test]
fn a_file_never_saved_is_renamed_in_the_core() {
    let (workspace, disk) = Workspace::in_memory();
    create(&workspace, A, A_TEXT);

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!((disk.read(A), disk.read(B)), (None, None));
    assert_eq!(all_nodes(&workspace, A), Err(no_such_file(A)));
    assert_unsaved(&workspace, &[(B, false)]);
    save(&workspace);
    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
}

#[test]
fn a_file_not_open_is_not_opened() {
    let (workspace, disk) = workspace_with(A, A_TEXT);

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
    disk.write(B, OTHER_TEXT);
    let node = all_nodes(&workspace, B).unwrap()[0].id;
    assert_eq!(node.version, Text::new(OTHER_TEXT).version());
    let events = replace(&workspace, B, held(node), EDITED);
    assert_eq!(
        events,
        [Event::FileChanged {
            file: file(B),
            old: Text::new(OTHER_TEXT).version(),
            new: Text::new(EDITED).version(),
            author: Author::Person,
        }]
    );
}

#[test]
fn a_disk_change_comes_first_in_the_events() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    save(&workspace);
    disk.write(A, OTHER_TEXT);

    let events = rename(&workspace, A, B);

    assert_eq!(
        events,
        Ok(vec![
            Event::FileChanged {
                file: file(A),
                old: Text::new(EDITED).version(),
                new: Text::new(OTHER_TEXT).version(),
                author: Author::Disk,
            },
            renamed(A, B),
        ])
    );
    assert_eq!(text_now(&workspace, B), OTHER_TEXT);
    assert_unsaved(&workspace, &[]);
}

#[test]
fn something_at_the_new_path_is_refused() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.write(B, OTHER_TEXT);
    disk.write_bytes("src/bytes", &[0xff, 0xfe]);
    create(&workspace, "src/new.rs", OTHER_TEXT);

    for taken in [B, "src/bytes", "src/new.rs", A] {
        assert_eq!(rename(&workspace, A, taken), Err(already_there(taken)));
    }

    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
    assert_eq!(disk.read(B).as_deref(), Some(OTHER_TEXT));
    assert_eq!(disk.read("src/new.rs"), None);
    assert_eq!(text_now(&workspace, A), EDITED);
    assert_eq!(text_now(&workspace, "src/new.rs"), OTHER_TEXT);
    assert_unsaved(&workspace, &[(A, false), ("src/new.rs", false)]);
}

#[test]
fn a_file_that_appears_meanwhile_is_not_replaced() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.appears_at_next_new_file(B, OTHER_TEXT);

    assert_eq!(rename(&workspace, A, B), Err(already_there(B)));

    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
    assert_eq!(disk.read(B).as_deref(), Some(OTHER_TEXT));
    assert_unsaved(&workspace, &[(A, false)]);
}

#[test]
fn a_path_beneath_a_file_is_refused() {
    let (workspace, disk) = workspace_with(A, A_TEXT);

    assert_eq!(
        rename(&workspace, A, "src/a.rs/b.rs"),
        Err(Refusal::Disk {
            file: file("src/a.rs/b.rs"),
            message: "src/a.rs is not a folder".to_string(),
        })
    );
    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
}

#[test]
fn a_disk_that_moved_is_for_the_person() {
    let changed_on_disk = Refusal::ChangedOnDisk { file: file(A) };

    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.write(A, OTHER_TEXT);
    assert_eq!(rename(&workspace, A, B), Err(changed_on_disk.clone()));
    assert_eq!(disk.read(A).as_deref(), Some(OTHER_TEXT));
    assert_eq!(disk.read(B), None);
    assert_unsaved(&workspace, &[(A, true)]);

    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.delete(A);
    assert_eq!(rename(&workspace, A, B), Err(changed_on_disk));
    assert_eq!(disk.read(B), None);
    assert_unsaved(&workspace, &[(A, true)]);
    assert_eq!(text_now(&workspace, A), EDITED);
}

#[test]
fn no_such_file_and_not_utf8() {
    let (workspace, disk) = Workspace::in_memory();
    assert_eq!(rename(&workspace, A, B), Err(no_such_file(A)));

    disk.write_bytes(A, &[0xff, 0xfe]);
    assert_eq!(
        rename(&workspace, A, B),
        Err(Refusal::NotUtf8 { file: file(A) })
    );
    assert_eq!(disk.read(B), None);
}

#[test]
fn a_name_of_another_language_is_parsed_again() {
    let (workspace, _disk) = workspace_with("notes.txt", "not rust");
    rename(&workspace, "notes.txt", "notes.rs").unwrap();
    assert_eq!(all_nodes(&workspace, "notes.rs").unwrap().len(), 1);

    let (workspace, disk) = workspace_with("a.txt", "a note\n");
    let before_the_edit = whole(&workspace, "a.txt");
    replace_whole(&workspace, "a.txt", A_TEXT);
    let after_the_edit = whole(&workspace, "a.txt");
    // Before the rename the version is known, and the id is refused only as a guess.
    assert_eq!(
        read(&workspace, "a.txt", before_the_edit.clone()),
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );

    rename(&workspace, "a.txt", "a.rs").unwrap();

    let kinds: Vec<String> = all_nodes(&workspace, "a.rs")
        .unwrap()
        .into_iter()
        .map(|line| line.kind)
        .collect();
    assert!(kinds.contains(&"function_item".to_string()), "{kinds:?}");
    assert_eq!(disk.read("a.rs").as_deref(), Some("a note\n"));
    assert_unsaved(&workspace, &[("a.rs", false)]);
    assert_eq!(
        read(&workspace, "a.rs", before_the_edit),
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
    // The hash of the file's own node covers the nodes now found in it, so it is another hash. A
    // read follows the version and the position, and answers with the node as it is now.
    let now = read(&workspace, "a.rs", after_the_edit).unwrap();
    assert_eq!(now.text, A_TEXT);
}

#[test]
fn a_change_of_case() {
    let (workspace, disk) = workspace_with("readme.md", "# Title\n");

    assert_eq!(
        rename(&workspace, "readme.md", "README.md"),
        Ok(vec![renamed("readme.md", "README.md")])
    );

    assert_eq!(disk.read("readme.md"), None);
    assert_eq!(disk.read("README.md").as_deref(), Some("# Title\n"));
}
