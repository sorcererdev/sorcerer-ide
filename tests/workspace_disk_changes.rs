//! What the workspace hears of changes on the disk: one wait for events and for paths told.

use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::{Author, Event, FilePath};

#[test]
fn a_path_told_wakes_the_wait() {
    let (_workspace, disk, announced) = Workspace::in_memory_announcing();

    disk.tell_changed("src/a.rs");

    let heard = announced.wait().unwrap();
    assert_eq!(heard.events, Vec::<Event>::new());
    assert!(heard.disk_changed);
}

#[test]
fn a_path_told_twice_waits_once() {
    let (_workspace, disk, announced) = Workspace::in_memory_announcing();

    disk.tell_changed("src/a.rs");
    disk.tell_changed("src/a.rs");

    assert!(announced.wait().unwrap().disk_changed);
    announced.end();
    assert_eq!(announced.wait(), None);
}

#[test]
fn events_and_a_path_come_in_one_wait() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    let request = CreateFileRequest {
        file: FilePath::new("src/one.rs").unwrap(),
        text: "fn a() {}\n".to_string(),
        author: Author::Person,
    };
    let created = create_file(&workspace, &request).unwrap();

    disk.tell_changed("src/a.rs");

    let heard = announced.wait().unwrap();
    assert_eq!(heard.events, created.events);
    assert!(heard.disk_changed);
}
