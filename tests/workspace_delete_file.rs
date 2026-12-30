//! `delete_file` in `workspace` (§5.7): a file goes from the disk at once, with the id of its own
//! node, whatever is unsaved; a node inside it is refused before the id is judged; and the disk
//! is touched only when every refusal has been ruled out.

mod support;

use sorcerer_ide::kernel::diff::diff;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{
    Author, Event, FilePath, HeldNode, NodeLine, ReadAgain, Refusal, short_id,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{CLOCK_A, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, file_changed, held};

const SECOND_TEST: u32 = 113;

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn workspace_with(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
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

/// The id of the node at `position` of the file as it is now, as an author holds it.
fn held_at(workspace: &Workspace, path: &str, position: u32) -> HeldNode {
    held(all_nodes(workspace, path).unwrap()[position as usize].id)
}

fn delete(workspace: &Workspace, path: &str, node: HeldNode) -> Result<Vec<Event>, Refusal> {
    let request = DeleteFileRequest {
        file: file(path),
        node,
        author: Author::Person,
    };
    delete_file(workspace, &request)
}

/// Replaces the whole text of the file at `path`, its node 0.
fn replace_whole(workspace: &Workspace, path: &str, text: &str) {
    let request = ReplaceNodeRequest {
        file: file(path),
        node: held_at(workspace, path, 0),
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap();
}

fn save(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

fn nothing_unsaved(workspace: &Workspace) {
    assert_eq!(unsaved_files(workspace), Ok(vec![]));
}

fn changed_on_disk(path: &str) -> Refusal {
    Refusal::ChangedOnDisk { file: file(path) }
}

#[test]
fn a_file_is_deleted_at_once() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let node = held_at(&workspace, CLOCK_PATH, 0);

    let events = delete(&workspace, CLOCK_PATH, node).unwrap();

    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(
        events,
        [Event::FileDeleted {
            file: file(CLOCK_PATH),
            version: Text::new(CLOCK_A).version(),
            text: Text::new(CLOCK_A),
            author: Author::Person,
        }]
    );
    assert_eq!(
        all_nodes(&workspace, CLOCK_PATH),
        Err(Refusal::NoSuchFile {
            file: file(CLOCK_PATH)
        })
    );
    nothing_unsaved(&workspace);
}

#[test]
fn unsaved_edits_do_not_stop_it() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");
    let node = held_at(&workspace, CLOCK_PATH, 0);

    let events = delete(&workspace, CLOCK_PATH, node).unwrap();

    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(
        events,
        [Event::FileDeleted {
            file: file(CLOCK_PATH),
            version: Text::new("fn b() {}\n").version(),
            text: Text::new("fn b() {}\n"),
            author: Author::Person,
        }]
    );
    nothing_unsaved(&workspace);
}

#[test]
fn an_id_from_before_an_edit_is_refused() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let before = held_at(&workspace, CLOCK_PATH, 0);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");

    let refused = delete(&workspace, CLOCK_PATH, before);

    assert!(
        matches!(refused, Err(Refusal::NodeChanged { .. })),
        "{refused:?}"
    );
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some(CLOCK_A));
    let held_text = all_nodes(&workspace, CLOCK_PATH).unwrap()[0].id.version;
    assert_eq!(held_text, Text::new("fn b() {}\n").version());
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(CLOCK_PATH),
            disk_moved: false
        }])
    );
}

#[test]
fn an_id_read_before_another_program_rewrote_the_file_is_refused() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let before = held_at(&workspace, CLOCK_PATH, 0);
    disk.write(CLOCK_PATH, "fn c() {}\n");

    let refused = delete(&workspace, CLOCK_PATH, before);

    assert_eq!(refused, Err(Refusal::ReadAgain(ReadAgain::VersionNotKept)));
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some("fn c() {}\n"));
    nothing_unsaved(&workspace);
}

#[test]
fn a_file_gone_under_unsaved_edits_is_for_the_person() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");
    let node = held_at(&workspace, CLOCK_PATH, 0);
    disk.delete(CLOCK_PATH);

    assert_eq!(
        delete(&workspace, CLOCK_PATH, node),
        Err(changed_on_disk(CLOCK_PATH))
    );
    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(CLOCK_PATH),
            disk_moved: true
        }])
    );
}

#[test]
fn a_file_never_saved_is_only_closed() {
    let (workspace, disk) = Workspace::in_memory();
    let request = CreateFileRequest {
        file: file(SYSTEM_CLOCK_PATH),
        text: SYSTEM_CLOCK.to_string(),
        author: Author::Person,
    };
    let created = create_file(&workspace, &request).unwrap();
    assert_eq!(short_id(&created.file.id), "0@6c751d0e.4671137c");

    let events = delete(&workspace, SYSTEM_CLOCK_PATH, held(created.file.id)).unwrap();

    assert_eq!(
        events,
        [Event::FileDeleted {
            file: file(SYSTEM_CLOCK_PATH),
            version: Text::new(SYSTEM_CLOCK).version(),
            text: Text::new(SYSTEM_CLOCK),
            author: Author::Person,
        }]
    );
    assert_eq!(disk.read(SYSTEM_CLOCK_PATH), None);
    nothing_unsaved(&workspace);
    assert!(create_file(&workspace, &request).is_ok());
}

#[test]
fn a_node_inside_the_file_is_refused() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);

    for position in [1, SECOND_TEST] {
        let node = held_at(&workspace, CLOCK_PATH, position);
        let refused = delete(&workspace, CLOCK_PATH, node).unwrap_err();
        assert_eq!(
            refused,
            Refusal::NodeInsideTheFile {
                file: file(CLOCK_PATH)
            }
        );
    }
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some(CLOCK_A));
    assert!(all_nodes(&workspace, CLOCK_PATH).is_ok());
}

#[test]
fn a_node_inside_the_file_is_refused_before_its_id_is_judged() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let inside = held_at(&workspace, CLOCK_PATH, SECOND_TEST);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");

    let refused = delete(&workspace, CLOCK_PATH, inside).unwrap_err();

    assert_eq!(
        refused,
        Refusal::NodeInsideTheFile {
            file: file(CLOCK_PATH)
        }
    );
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some(CLOCK_A));
}

#[test]
fn a_disk_that_moved_is_for_the_person() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");
    let node = held_at(&workspace, CLOCK_PATH, 0);
    disk.write(CLOCK_PATH, "fn c() {}\n");

    assert_eq!(
        delete(&workspace, CLOCK_PATH, node),
        Err(changed_on_disk(CLOCK_PATH))
    );
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some("fn c() {}\n"));
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(CLOCK_PATH),
            disk_moved: true
        }])
    );

    let (workspace, disk) = Workspace::in_memory();
    let request = CreateFileRequest {
        file: file(SYSTEM_CLOCK_PATH),
        text: SYSTEM_CLOCK.to_string(),
        author: Author::Person,
    };
    let created = create_file(&workspace, &request).unwrap();
    disk.write(SYSTEM_CLOCK_PATH, "fn c() {}\n");

    assert_eq!(
        delete(&workspace, SYSTEM_CLOCK_PATH, held(created.file.id)),
        Err(changed_on_disk(SYSTEM_CLOCK_PATH))
    );
    assert_eq!(disk.read(SYSTEM_CLOCK_PATH).as_deref(), Some("fn c() {}\n"));
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![UnsavedFile {
            file: file(SYSTEM_CLOCK_PATH),
            disk_moved: true
        }])
    );
}

#[test]
fn a_disk_change_comes_first_in_the_events() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    replace_whole(&workspace, CLOCK_PATH, "fn b() {}\n");
    save(&workspace);
    disk.write(CLOCK_PATH, "fn c() {}\n");
    let node = held_at(&workspace, CLOCK_PATH, 0);

    let events = delete(&workspace, CLOCK_PATH, node).unwrap();

    assert_eq!(
        events,
        [
            file_changed(
                CLOCK_PATH,
                "fn b() {}\n",
                diff(&Text::new("fn b() {}\n"), &Text::new("fn c() {}\n")),
                2,
                Author::Disk
            ),
            Event::FileDeleted {
                file: file(CLOCK_PATH),
                version: Text::new("fn c() {}\n").version(),
                text: Text::new("fn c() {}\n"),
                author: Author::Person,
            },
        ]
    );
    assert_eq!(disk.read(CLOCK_PATH), None);
}

#[test]
fn no_such_file_and_not_utf8() {
    let (workspace, disk) = Workspace::in_memory();
    let node = held_at(&workspace_with(CLOCK_PATH, CLOCK_A).0, CLOCK_PATH, 0);
    assert_eq!(
        delete(&workspace, CLOCK_PATH, node.clone()),
        Err(Refusal::NoSuchFile {
            file: file(CLOCK_PATH)
        })
    );

    disk.write_bytes(CLOCK_PATH, &[0xff, 0xfe]);
    assert_eq!(
        delete(&workspace, CLOCK_PATH, node),
        Err(Refusal::NotUtf8 {
            file: file(CLOCK_PATH)
        })
    );
}

#[test]
fn a_file_that_does_not_parse_can_be_deleted() {
    let (workspace, disk) = workspace_with("src/broken.rs", "fn (\n");
    assert_eq!(all_nodes(&workspace, "src/broken.rs").unwrap().len(), 1);
    let node = held_at(&workspace, "src/broken.rs", 0);

    let events = delete(&workspace, "src/broken.rs", node).unwrap();

    assert_eq!(events.len(), 1);
    assert_eq!(disk.read("src/broken.rs"), None);
}
