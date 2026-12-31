//! What happens to a file after an agent's call measured it, and before the call puts it in the list.
//!
//! Each call names `notes.txt` first and version A of `fixed_clock.rs` second. The disk has another text of the second, which
//! the call parses with no lock held. During that parse something happens to `notes.txt`, on the call's own thread.

mod support;

use std::sync::Arc;

use sorcerer_ide::documents::commands::add_blocks::{
    AddBlocksRequest, AddedOrNot, BlockToAdd, add_blocks,
};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{DocumentName, DocumentsRefusal, Place};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::open_whole_file::open_whole_file;
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, Refusal, TextEdit, TimeOfTheVersion};
use support::document_core::{block_to_add, file, first_agent};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, VERSION_A, held};

const NOTES: &str = "notes.txt";

/// The answer for `notes.txt`, which is open with an unsaved `// ` at its start, where `happening` comes after it was
/// measured.
fn answer_where(happening: impl FnOnce(&Workspace) + Send + 'static) -> AddedOrNot {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let workspace = Arc::new(workspace);
    disk.write(NOTES, "one\n");
    disk.write(A_PATH, VERSION_A);
    for path in [NOTES, A_PATH] {
        open_whole_file(&workspace, &file(path)).unwrap();
    }
    type_at_the_start(&workspace);
    // Without this the call parses the notes, and what is to happen comes before they are measured.
    settle(&workspace, &file(NOTES)).unwrap();
    disk.write(A_PATH, &format!("\n{VERSION_A}"));
    let documents = Documents::in_memory(Arc::clone(&workspace));
    parses.during_the_next(move || happening(&workspace));

    let mut answers = add_blocks(&documents, &both_files()).unwrap();

    assert!(matches!(answers[1], AddedOrNot::Added(_)));
    answers.remove(0)
}

fn type_at_the_start(workspace: &Workspace) {
    let now = file_text(workspace, &file(NOTES)).unwrap();
    let request = EditTextRequest {
        edits: vec![TextEdit {
            file: file(NOTES),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            time: TimeOfTheVersion::Latest,
            range: 0..0,
            text: "// ".to_string(),
        }],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

fn both_files() -> AddBlocksRequest {
    let whole = |path: &str| -> BlockToAdd { block_to_add(path, None, "shows it") };
    AddBlocksRequest {
        document: DocumentName::main(),
        agent: first_agent(),
        blocks: vec![whole(NOTES), whole(A_PATH)],
        place: Place::Bottom,
    }
}

fn is_no_such_file(answer: &AddedOrNot) -> bool {
    matches!(
        answer,
        AddedOrNot::Refused(DocumentsRefusal::Workspace(Refusal::NoSuchFile { .. }))
    )
}

fn save_the_notes(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: Some(file(NOTES)),
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

#[test]
fn a_file_that_was_renamed_meanwhile_is_refused() {
    let answer = answer_where(|workspace| {
        let request = RenameFileRequest {
            file: file(NOTES),
            to: file("other.txt"),
            author: Author::Person,
        };
        rename_file(workspace, &request).unwrap();
    });

    assert!(is_no_such_file(&answer), "{answer:?}");
}

#[test]
fn a_file_that_was_deleted_meanwhile_is_refused() {
    let answer = answer_where(|workspace| {
        let all = NodesRequest {
            file: file(NOTES),
            kind: None,
            lines: None,
        };
        let request = DeleteFileRequest {
            file: file(NOTES),
            node: held(nodes(workspace, &all).unwrap()[0].id),
            author: Author::Person,
        };
        delete_file(workspace, &request).unwrap();
    });

    assert!(is_no_such_file(&answer), "{answer:?}");
}

#[test]
fn a_file_that_was_saved_meanwhile_is_told_as_saved() {
    let unsaved = |answer: AddedOrNot| match answer {
        AddedOrNot::Added(block) => block.unsaved,
        other => panic!("{other:?}"),
    };

    assert!(unsaved(answer_where(|_| ())));
    assert!(!unsaved(answer_where(save_the_notes)));
}
