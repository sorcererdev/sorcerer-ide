//! `changes_after`: the changes that the workspace keeps of a file, after one that the caller knows.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, ChangeNumber, FilePath, Refusal, TextEdit};
use support::{A_PATH, VERSION_A, VERSION_D};

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// Types `text` in place of `range` of version A's file as it is now.
fn type_in(workspace: &Workspace, range: Range<usize>, text: &str) {
    let now = file_text(workspace, &file(A_PATH)).unwrap();
    let edit = TextEdit {
        file: file(A_PATH),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        range,
        last_change: None,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

/// The numbers of the changes after `after`, and the version the file is said to have.
fn numbers_after(workspace: &Workspace, after: Option<ChangeNumber>) -> (Vec<u64>, String) {
    let request = ChangesAfterRequest {
        file: file(A_PATH),
        after,
    };
    let after = changes_after(workspace, &request).unwrap();
    let numbers = after.changes.iter().map(|change| change.number.get());
    (
        numbers.collect(),
        after.version.to_string()[..8].to_string(),
    )
}

#[test]
fn it_gives_the_changes_after_the_one_named() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, 1037..1037, "(");
    type_in(&workspace, 1038..1038, ")");
    let first = ChangeNumber::FIRST;

    let version_c = "f7dc094e".to_string();
    assert_eq!(
        numbers_after(&workspace, None),
        (vec![1, 2], version_c.clone())
    );
    assert_eq!(
        numbers_after(&workspace, Some(first)),
        (vec![2], version_c.clone())
    );
    assert_eq!(
        numbers_after(&workspace, Some(first.next())),
        (Vec::new(), version_c)
    );
}

#[test]
fn a_file_that_is_not_open_has_no_changes_and_the_disks_version() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);

    let version_a = "5613ed51".to_string();
    assert_eq!(numbers_after(&workspace, None), (Vec::new(), version_a));

    disk.delete(A_PATH);
    let request = ChangesAfterRequest {
        file: file(A_PATH),
        after: None,
    };
    let refused = changes_after(&workspace, &request).unwrap_err();
    assert_eq!(refused, Refusal::NoSuchFile { file: file(A_PATH) });
}

/// A change of the disk has no number until a command takes it in.
#[test]
fn a_change_of_the_disk_that_no_command_took_in_is_not_given() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, 0..0, "");
    disk.write(A_PATH, &VERSION_D);

    let version_a = "5613ed51".to_string();
    assert_eq!(numbers_after(&workspace, None), (vec![1], version_a));
}
