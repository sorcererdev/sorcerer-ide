//! The file of the person's notes: where it is made, and that it is made once.

mod support;

use sorcerer_ide::notes::commands::open_notes::open_notes;
use sorcerer_ide::notes::main::Notes;
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use support::notes_core::{NOTES, notes_over};
use support::task_core::TaskCore;

const IGNORE: &str = ".sorcerer-ide/.gitignore";

fn room() -> (TaskCore, Notes) {
    let core = TaskCore::new();
    let notes = notes_over(&core);
    (core, notes)
}

#[test]
fn open_notes_makes_the_file_and_has_git_ignore_its_folder() {
    let (core, notes) = room();

    let file = open_notes(&notes).unwrap();

    assert_eq!(file.as_str(), NOTES);
    assert_eq!(core.core.disk.read(NOTES).as_deref(), Some(""));
    assert_eq!(core.core.disk.read(IGNORE).as_deref(), Some("*\n"));
    assert_eq!(unsaved_files(&core.core.workspace), Ok(vec![]));
}

#[test]
fn open_notes_twice_changes_nothing() {
    let (core, notes) = room();
    open_notes(&notes).unwrap();
    core.core.announced.take();

    open_notes(&notes).unwrap();

    assert_eq!(core.core.announced.take(), []);
}

#[test]
fn notes_that_are_there_keep_their_text() {
    let (core, notes) = room();
    core.core.disk.write(NOTES, "a thought\n");

    open_notes(&notes).unwrap();

    assert_eq!(core.core.disk.read(NOTES).as_deref(), Some("a thought\n"));
    assert_eq!(core.core.disk.read(IGNORE).as_deref(), Some("*\n"));
}
