//! A command on a node is worked out with no lock held, its own parse too, so a key gets in meanwhile.
//! What was worked out is used only when the file is still the one it was worked out from.
//!
//! Each test has something happen on the command's own thread during its parse. If the command holds the
//! lock then, the test hangs.

mod support;

use std::sync::Arc;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{ParsesCounted, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::{
    Author, Beside, FilePath, HeldNode, Refusal, SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::{A_PATH, AT_RENAMED, VERSION_A, held};

/// The function `at` of version A, by its position.
const AT: u32 = 88;

const AGENT: Author = Author::Session(SessionNumber::FIRST);

const OTHER_PATH: &str = "src/other.rs";

/// Version A and another file, both open with nothing left to settle.
fn two_open_files() -> (Arc<Workspace>, TestDisk, ParsesCounted) {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    disk.write(OTHER_PATH, "fn other() {}\n");
    for path in [A_PATH, OTHER_PATH] {
        type_a_line_end(&workspace, path);
        assert_eq!(settle(&workspace, &file(path)), Ok(Settled::Recorded));
    }
    (Arc::new(workspace), disk, parses)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The person types a line end at the start of the file.
fn type_a_line_end(workspace: &Workspace, path: &str) {
    let now = file_text(workspace, &file(path)).unwrap();
    let edit = TextEdit {
        file: file(path),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        range: 0..0,
        time: TimeOfTheVersion::Latest,
        text: "\n".to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

fn id_at(workspace: &Workspace, position: u32) -> HeldNode {
    let request = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    held(nodes(workspace, &request).unwrap()[position as usize].id)
}

fn replace(workspace: &Workspace, node: &HeldNode, text: &str) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: node.clone(),
        text: text.to_string(),
        author: AGENT,
    };
    replace_node(workspace, &request)
}

fn text_now(workspace: &Workspace) -> String {
    file_text(workspace, &file(A_PATH)).unwrap().text
}

/// The text after `command` on the function `at`, with a line end typed while the command parses the
/// text it made. The file starts with one line end, so with that key it starts with two.
fn text_after_a_key_during_the_own_parse(command: impl FnOnce(&Workspace, HeldNode)) -> String {
    let (workspace, _disk, parses) = two_open_files();
    let at = id_at(&workspace, AT);
    let typist = Arc::clone(&workspace);
    parses.during_the_next(move || type_a_line_end(&typist, A_PATH));

    command(&workspace, at);

    text_now(&workspace)
}

#[test]
fn a_key_gets_in_while_a_replace_parses_its_own_text() {
    let text = text_after_a_key_during_the_own_parse(|workspace, at| {
        replace(workspace, &at, AT_RENAMED).unwrap();
    });

    assert!(text.starts_with("\n\n"));
    assert!(text.contains(AT_RENAMED));
}

#[test]
fn a_key_gets_in_while_an_insert_parses_its_own_text() {
    let text = text_after_a_key_during_the_own_parse(|workspace, at| {
        let insert = InsertNodeRequest {
            file: file(A_PATH),
            beside: Beside::After(at),
            text: "fn more() {}".to_string(),
            author: AGENT,
        };
        insert_node(workspace, &insert).unwrap();
    });

    assert!(text.starts_with("\n\n"));
    assert_eq!(text.matches("fn more() {}").count(), 1);
}

#[test]
fn a_key_gets_in_while_a_delete_parses_its_own_text() {
    let text = text_after_a_key_during_the_own_parse(|workspace, at| {
        let delete = DeleteNodeRequest {
            file: file(A_PATH),
            node: at,
            author: AGENT,
        };
        delete_node(workspace, &delete).unwrap();
    });

    assert!(text.starts_with("\n\n"));
    assert!(!text.contains("fn at("));
}

/// Another author replaces the same node while the first replace is worked out. The first was worked out
/// from a text that is gone, so it is worked out again, and refused.
#[test]
fn the_same_node_replaced_meanwhile_is_not_overwritten() {
    let (workspace, _disk, parses) = two_open_files();
    let at = id_at(&workspace, AT);
    let (other, same_node) = (Arc::clone(&workspace), at.clone());
    parses.during_the_next(move || drop(replace(&other, &same_node, AT_RENAMED).unwrap()));

    let refused = replace(&workspace, &at, "fn overwritten() {}");

    assert!(matches!(refused, Err(Refusal::NodeChanged { .. })));
    assert!(text_now(&workspace).contains(AT_RENAMED));
}

/// The file is deleted while a replace in it is worked out: it stays deleted.
#[test]
fn a_file_deleted_meanwhile_does_not_come_back() {
    let (workspace, disk, parses) = two_open_files();
    let at = id_at(&workspace, AT);
    let delete = DeleteFileRequest {
        file: file(A_PATH),
        node: id_at(&workspace, 0),
        author: AGENT,
    };
    let other = Arc::clone(&workspace);
    parses.during_the_next(move || drop(delete_file(&other, &delete).unwrap()));

    let refused = replace(&workspace, &at, AT_RENAMED);

    assert!(matches!(refused, Err(Refusal::NoSuchFile { .. })));
    assert_eq!(disk.read(A_PATH), None);
    assert!(file_text(&workspace, &file(A_PATH)).is_err());
}

/// A key in another file is no reason to work the replace out again, and it is not lost.
#[test]
fn a_key_in_another_file_does_not_send_the_command_back() {
    let (workspace, _disk, parses) = two_open_files();
    let at = id_at(&workspace, AT);
    let typist = Arc::clone(&workspace);
    parses.during_the_next(move || type_a_line_end(&typist, OTHER_PATH));
    let parsed = parses.so_far();

    replace(&workspace, &at, AT_RENAMED).unwrap();

    assert_eq!(parses.so_far(), parsed + 1);
    assert!(text_now(&workspace).contains(AT_RENAMED));
    let other = file_text(&workspace, &file(OTHER_PATH)).unwrap().text;
    assert_eq!(other, "\n\nfn other() {}\n");
}
