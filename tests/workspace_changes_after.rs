//! `changes_after`: the changes that the workspace keeps of a file, after one that the caller knows.
//! `text_and_changes` gives them with the text they led to.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::text_and_changes::text_and_changes;
use sorcerer_ide::workspace::{Author, FilePath, LastChange, Refusal, TextEdit, TimeOfTheVersion};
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
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

/// The numbers of the changes after change `after`, all of them for 0, and the version the file is said
/// to have.
fn numbers_after(workspace: &Workspace, after: u64) -> (Vec<u64>, String) {
    let request = ChangesAfterRequest {
        file: file(A_PATH),
        after: LastChange::of_number_or_zero(after),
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

    let version_c = || "f7dc094e".to_string();
    assert_eq!(numbers_after(&workspace, 0), (vec![1, 2], version_c()));
    assert_eq!(numbers_after(&workspace, 1), (vec![2], version_c()));
    assert_eq!(numbers_after(&workspace, 2), (Vec::new(), version_c()));
}

#[test]
fn a_file_that_is_not_open_has_no_changes_and_the_disks_version() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);

    let version_a = "5613ed51".to_string();
    assert_eq!(numbers_after(&workspace, 0), (Vec::new(), version_a));

    disk.delete(A_PATH);
    let request = ChangesAfterRequest {
        file: file(A_PATH),
        after: LastChange::NoneYet,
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
    assert_eq!(numbers_after(&workspace, 0), (vec![1], version_a));
}

/// A file that went and is back is one that moved on the disk: its return has no number either until a
/// command takes it in, and what is given is the text that went.
#[test]
fn a_file_that_came_back_is_given_as_it_was_held_until_its_return_is_taken_in() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, 0..0, "");
    disk.delete(A_PATH);
    disk.tell_something_changed();
    while take_in_from_disk(&workspace) == Ok(MoreWaits::Yes) {}
    disk.write(A_PATH, &VERSION_D);

    let version_a = "5613ed51".to_string();
    assert_eq!(numbers_after(&workspace, 0), (vec![1], version_a));
}

/// The last change given is the one that gave the text. A newer text on the disk is not read until a
/// command has taken it in.
#[test]
fn the_text_comes_with_the_changes_that_led_to_it() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, 1037..1037, "(");
    type_in(&workspace, 1037..1038, "");
    let request = ChangesAfterRequest {
        file: file(A_PATH),
        after: LastChange::of_number_or_zero(1),
    };
    let take_in = || {
        disk.tell_something_changed();
        while take_in_from_disk(&workspace) == Ok(MoreWaits::Yes) {}
    };

    let now = text_and_changes(&workspace, &request).unwrap();
    disk.write(A_PATH, &VERSION_D);
    let before_it_is_taken_in = text_and_changes(&workspace, &request).unwrap();
    take_in();
    let once_taken_in = text_and_changes(&workspace, &request).unwrap();
    disk.delete(A_PATH);
    take_in();
    let refused = text_and_changes(&workspace, &request).unwrap_err();

    assert_eq!(now.text.text, VERSION_A);
    assert_eq!(now.changes.len(), 1);
    assert_eq!(now.changes[0].new, now.text.version);
    let last = LastChange::Numbered(now.changes[0].number);
    assert_eq!((last, last.number_or_zero()), (now.text.last_change, 2));
    assert_eq!(before_it_is_taken_in, now);
    assert_eq!(once_taken_in.text.text, *VERSION_D);
    let numbers: Vec<u64> = once_taken_in
        .changes
        .iter()
        .map(|change| change.number.get())
        .collect();
    assert_eq!(numbers, [2, 3]);
    assert_eq!(refused, Refusal::NoSuchFile { file: file(A_PATH) });
}
