//! The notes are opened: old ones become blocks once, each block has its file, and no text is ever lost.

mod support;

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::main::TestStore;
use sorcerer_ide::documents::{BlockNumber, Place};
use sorcerer_ide::notes::ToMake;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::workspace::Author;
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use support::blocks_core::{BlocksCore, OLD_NOTES, notes_document};
use support::document_core::file;
use support::told;

/// Has the old notes as the one block of the document, as an older core had.
fn shows_the_old_notes(core: &BlocksCore) {
    open_document(core.documents(), &notes_document()).unwrap();
    let request = AddBlockRequest {
        document: notes_document(),
        file: file(OLD_NOTES),
        node: None,
        at: None,
        place: Place::Bottom,
    };
    add_block(core.documents(), &request).unwrap();
}

fn take_out(core: &BlocksCore, index: usize) {
    let BlockNumber(number) = core.blocks()[index].number;
    remove_block(core.documents(), &notes_document(), BlockNumber(number)).unwrap();
}

/// Makes an empty note where there is no block, as `i` does on the page of the empty notes.
fn begins_a_note(core: &BlocksCore) {
    let request = MakeHereRequest {
        at: None,
        what: ToMake::ANote,
    };
    make_here(&core.notes, &request).unwrap();
}

#[test]
fn looking_at_the_notes_makes_nothing() {
    let core = BlocksCore::new();

    core.opens();
    core.opens();

    assert!(core.shows().is_empty());
    assert_eq!(core.on_disk(".gitignore"), None);
    assert_eq!(core.on_disk("blocks/1.md"), None);
}

/// It is a step of the person's own, so one undo leaves the notes as they were. No file is deleted.
#[test]
fn the_first_note_makes_the_folder_that_git_ignores() {
    let core = BlocksCore::new();
    core.opens();

    begins_a_note(&core);

    assert_eq!(core.shows(), ["note 0 "]);
    assert_eq!(core.on_disk(".gitignore").as_deref(), Some("*\n"));
    assert_eq!(core.on_disk("blocks/1.md").as_deref(), Some(""));
    assert_eq!(unsaved_files(&core.tasks.core.workspace), Ok(vec![]));
    core.undoes().unwrap();
    assert!(core.shows().is_empty());
    assert_eq!(core.on_disk("blocks/1.md").as_deref(), Some(""));
}

#[test]
fn notes_that_are_open_stay_as_they_are() {
    let core = BlocksCore::new();
    core.opens();
    let before = core.blocks();
    told(core.documents());

    core.opens();

    assert_eq!(core.blocks(), before);
    assert_eq!(told(core.documents()), []);
}

#[test]
fn old_notes_become_blocks_and_are_kept_beside_them() {
    let old = "one\n- [?x3] which clock?\n  The fixed one.\n";
    let core = BlocksCore::with_old_notes(old);
    shows_the_old_notes(&core);

    core.opens();

    let shown = [
        "note 0 one\n",
        "question 0 which clock?\n",
        "answer 1 The fixed one.\n",
    ];
    assert_eq!(core.shows(), shown);
    assert_eq!(core.on_disk("notes.md"), None);
    assert_eq!(core.on_disk("notes-before-blocks.md").as_deref(), Some(old));
    assert_eq!(
        core.on_disk("blocks/3.md").as_deref(),
        Some("The fixed one.\n")
    );
    assert_eq!(unsaved_files(&core.tasks.core.workspace), Ok(vec![]));
}

#[test]
fn empty_old_notes_become_no_note() {
    let core = BlocksCore::with_old_notes("");
    shows_the_old_notes(&core);

    core.opens();

    assert!(core.shows().is_empty());
}

/// Without the `.gitignore` the next commit could take them in.
#[test]
fn old_notes_that_are_no_text_are_ignored_by_git_too() {
    let core = BlocksCore::new();
    core.tasks.core.disk.write_bytes(OLD_NOTES, b"f\xff\xfe\n");

    assert!(core.try_to_open().is_err());

    assert_eq!(core.on_disk(".gitignore").as_deref(), Some("*\n"));
}

/// The core ended after the blocks were laid out, and before the old notes had their new name.
#[test]
fn old_notes_that_are_there_still_become_blocks_above_the_others() {
    let core = BlocksCore::new();
    core.opens();
    begins_a_note(&core);
    core.tasks.core.disk.write(OLD_NOTES, "one\n");
    core.tasks
        .core
        .disk
        .write(".sorcerer-ide/notes-before-blocks.md", "an older one\n");

    core.opens();

    assert_eq!(core.shows(), ["note 0 one\n", "note 0 "]);
    let kept = core.on_disk("notes-before-blocks-2.md");
    assert_eq!(kept.as_deref(), Some("one\n"));
}

/// The core ended after it had made the files, and before a list named them.
#[test]
fn files_of_a_conversion_that_was_cut_short_are_set_aside() {
    let core = BlocksCore::with_old_notes("one\n");
    shows_the_old_notes(&core);
    core.tasks
        .core
        .disk
        .write(".sorcerer-ide/blocks/1.md", "one\n");

    core.opens();

    assert_eq!(core.shows(), ["note 0 one\n"]);
    assert_eq!(core.on_disk("removed/1.md").as_deref(), Some("one\n"));
}

#[test]
fn a_file_that_no_list_names_never_takes_the_place_of_another() {
    let core = BlocksCore::new();
    core.opens();
    begins_a_note(&core);
    for path in ["removed/3.md", "blocks/3.md", "blocks/mine.md"] {
        core.tasks
            .core
            .disk
            .write(&format!(".sorcerer-ide/{path}"), path);
    }

    core.opens();

    assert_eq!(
        core.on_disk("removed/3.md").as_deref(),
        Some("removed/3.md")
    );
    assert_eq!(
        core.on_disk("removed/3-2.md").as_deref(),
        Some("blocks/3.md")
    );
    assert_eq!(core.on_disk("blocks/3.md"), None);
    assert!(core.on_disk("blocks/mine.md").is_some());
}

#[test]
fn a_block_that_an_undo_can_show_keeps_its_file() {
    let core = BlocksCore::with_old_notes("one\n- [ ] two\n");
    core.opens();
    take_out(&core, 0);

    core.opens();
    core.undoes().unwrap();

    assert_eq!(core.shows(), ["note 0 one\n", "task 0 two\n"]);
}

#[test]
fn notes_whose_last_block_was_taken_out_stay_empty() {
    let core = BlocksCore::with_old_notes("one\n");
    core.opens();
    take_out(&core, 0);

    core.opens();
    assert!(core.shows().is_empty());

    core.undoes().unwrap();
    assert_eq!(core.shows(), ["note 0 one\n"]);
}

/// As in a folder without Git: the text is kept, and the kind is not.
#[test]
fn files_come_back_as_notes_where_no_list_was_kept() {
    let core = BlocksCore::new();
    for (path, text) in [("10.md", "ten\n"), ("2.md", "two\n")] {
        core.tasks
            .core
            .disk
            .write(&format!(".sorcerer-ide/blocks/{path}"), text);
    }
    core.tasks
        .core
        .disk
        .write_bytes(".sorcerer-ide/blocks/3.md", &[0xff]);
    // A window watches the document before it asks for the notes, which makes it.
    open_document(core.documents(), &notes_document()).unwrap();

    core.opens();

    assert_eq!(core.shows(), ["note 0 two\n", "note 0 ten\n"]);
}

#[test]
fn the_next_core_has_the_blocks_that_were_kept() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.tasks.core.disk.write(OLD_NOTES, "one\n- [?x3] two\n");
    first.opens();
    let files = ["blocks/1.md", "blocks/2.md"].map(|path| (path, first.on_disk(path).unwrap()));

    let next = BlocksCore::not_started(&store);
    for (path, text) in &files {
        next.tasks
            .core
            .disk
            .write(&format!(".sorcerer-ide/{path}"), text);
    }
    next.starts();
    next.opens();

    assert_eq!(next.shows(), ["note 0 one\n", "question 0 two\n"]);
}

/// They took everything out. What is gone for good from the list does not come back as notes.
#[test]
fn a_kept_list_with_no_blocks_brings_no_file_back() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.opens();
    begins_a_note(&first);
    take_out(&first, 0);
    save_document(first.documents(), &notes_document(), Author::Person).unwrap();
    first.tasks.core.follow();

    let next = BlocksCore::not_started(&store);
    next.tasks
        .core
        .disk
        .write(".sorcerer-ide/blocks/1.md", "one\n");
    next.starts();
    next.opens();

    assert!(next.shows().is_empty());
    assert_eq!(next.on_disk("removed/1.md").as_deref(), Some("one\n"));
}

/// Old notes that come back are laid out anew, and then no undo shows what was taken out before.
#[test]
fn what_was_typed_in_a_block_before_it_was_taken_out_is_set_aside_too() {
    let core = BlocksCore::with_old_notes("one\n- [ ] two\n");
    core.opens();
    core.types(1, "number ");
    take_out(&core, 0);
    core.tasks.core.disk.write(OLD_NOTES, "three\n");

    core.opens();

    assert_eq!(core.shows(), ["note 0 three\n", "task 0 two\n"]);
    let set_aside = core.on_disk("removed/1.md");
    assert_eq!(set_aside.as_deref(), Some("number one\n"));
}
