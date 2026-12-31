//! The file of the person's notes: where it is made, and that it is made once.

mod support;

use std::sync::Arc;

use sorcerer_ide::notes::commands::open_notes::open_notes;
use sorcerer_ide::notes::main::Notes;
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;

const NOTES: &str = ".sorcerer-ide/notes.md";
const IGNORE: &str = ".sorcerer-ide/.gitignore";

struct Room {
    workspace: Arc<Workspace>,
    disk: TestDisk,
    announced: Announced,
    notes: Notes,
}

fn room() -> Room {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    let workspace = Arc::new(workspace);
    Room {
        notes: Notes::over(Arc::clone(&workspace)),
        workspace,
        disk,
        announced,
    }
}

#[test]
fn open_notes_makes_the_file_and_has_git_ignore_its_folder() {
    let room = room();

    let file = open_notes(&room.notes).unwrap();

    assert_eq!(file.as_str(), NOTES);
    assert_eq!(room.disk.read(NOTES).as_deref(), Some(""));
    assert_eq!(room.disk.read(IGNORE).as_deref(), Some("*\n"));
    assert_eq!(unsaved_files(&room.workspace), Ok(vec![]));
}

#[test]
fn open_notes_twice_changes_nothing() {
    let room = room();
    open_notes(&room.notes).unwrap();
    room.announced.take();

    open_notes(&room.notes).unwrap();

    assert_eq!(room.announced.take(), []);
}

#[test]
fn notes_that_are_there_keep_their_text() {
    let room = room();
    room.disk.write(NOTES, "a thought\n");

    open_notes(&room.notes).unwrap();

    assert_eq!(room.disk.read(NOTES).as_deref(), Some("a thought\n"));
    assert_eq!(room.disk.read(IGNORE).as_deref(), Some("*\n"));
}
