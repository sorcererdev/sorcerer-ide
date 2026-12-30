//! `create_file` in `workspace` (§5.6): a new file is open and unsaved until it is saved, a save
//! never writes over a file that has appeared at its path, and a discard drops it.

mod support;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::bring_file_back::bring_file_back;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{Author, Event, FilePath, LastChange, NodeLine, Refusal};
use support::held;
use support::lines_of_nodes::{NodesRequest, nodes};

const NEW: &str = "src/new.rs";
const NEW_TEXT: &str = "fn a() {}\n";
/// The text another program puts at a path of ours.
const OTHER_TEXT: &str = "fn b() {}\n";

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn create(workspace: &Workspace, path: &str, text: &str) -> Result<Created, Refusal> {
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request)
}

/// A workspace with `src/new.rs` made and not saved, and its empty disk.
fn workspace_with_a_new_file() -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    create(&workspace, NEW, NEW_TEXT).unwrap();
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

/// Replaces the whole text of the file at `path`, its node 0.
fn replace_whole(workspace: &Workspace, path: &str, text: &str) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(path),
        node: held(all_nodes(workspace, path)?[0].id),
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request)
}

fn save(workspace: &Workspace, path: Option<&str>) -> Result<Vec<Event>, Refusal> {
    let request = SaveFileRequest {
        file: path.map(file),
        author: Author::Person,
    };
    save_file(workspace, &request)
}

fn discard(workspace: &Workspace, path: &str) -> Result<Vec<Event>, Refusal> {
    let request = DiscardEditsRequest {
        file: file(path),
        author: Author::Person,
    };
    discard_edits(workspace, &request)
}

fn unsaved(path: &str, disk_moved: bool) -> UnsavedFile {
    UnsavedFile {
        file: file(path),
        disk_moved,
    }
}

fn already_there(path: &str) -> Refusal {
    Refusal::AlreadyThere { file: file(path) }
}

fn changed_on_disk(path: &str) -> Refusal {
    Refusal::ChangedOnDisk { file: file(path) }
}

#[test]
fn a_new_file_is_open_and_unsaved() {
    let (workspace, disk) = Workspace::in_memory();

    let created = create(&workspace, NEW, NEW_TEXT).unwrap();

    let version = Text::new(NEW_TEXT).version();
    assert_eq!(created.file.id.position, 0);
    assert_eq!(created.file.id.version, version);
    assert_eq!(created.file.kind, "file");
    assert_eq!(created.file.lines, (1, 1));
    assert_eq!(
        created.events,
        [Event::FileCreated {
            file: file(NEW),
            version,
            text: Text::new(NEW_TEXT),
            last_change: LastChange::NoneYet,
            author: Author::Person,
        }]
    );
    assert_eq!(disk.read(NEW), None);
    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, false)]));
    let kinds: Vec<String> = all_nodes(&workspace, NEW)
        .unwrap()
        .into_iter()
        .map(|line| line.kind)
        .collect();
    assert!(kinds.contains(&"function_item".to_string()), "{kinds:?}");
    replace_whole(&workspace, NEW, OTHER_TEXT).unwrap();
    let refuse = CloseWorkspaceRequest {
        unsaved: Unsaved::Refuse,
    };
    assert_eq!(
        close_workspace(&workspace, &refuse),
        Err(Refusal::Unsaved {
            files: vec![file(NEW)]
        })
    );
}

#[test]
fn save_writes_a_new_file() {
    let (workspace, disk) = workspace_with_a_new_file();

    let events = save(&workspace, Some(NEW)).unwrap();

    assert_eq!(disk.read(NEW).as_deref(), Some(NEW_TEXT));
    assert_eq!(
        events,
        [Event::FileSaved {
            file: file(NEW),
            version: Text::new(NEW_TEXT).version(),
            author: Author::Person,
        }]
    );
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    replace_whole(&workspace, NEW, OTHER_TEXT).unwrap();
    save(&workspace, Some(NEW)).unwrap();
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
}

/// Also in a folder that is not there yet.
#[test]
fn an_empty_file_of_every_kind_is_made() {
    for path in [
        "a.rs",
        "a.toml",
        "a.md",
        "a.json",
        "a.yml",
        "a.yaml",
        "a.txt",
        "new/folder/a.rs",
    ] {
        let (workspace, disk) = Workspace::in_memory();

        create(&workspace, path, "").unwrap();
        assert_eq!(disk.read(path), None, "{path}");
        save(&workspace, Some(path)).unwrap();

        assert_eq!(disk.read(path).as_deref(), Some(""), "{path}");
    }
}

#[test]
fn a_file_already_there_is_refused() {
    let held_version = |workspace: &Workspace| all_nodes(workspace, NEW).unwrap()[0].id.version;

    let (on_the_disk, disk) = Workspace::in_memory();
    disk.write(NEW, OTHER_TEXT);
    let refused = create(&on_the_disk, NEW, NEW_TEXT).unwrap_err();
    assert_eq!(refused, already_there(NEW));
    assert_eq!(refused.text(), "there is already a file at src/new.rs.");
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));

    let (open, disk) = Workspace::in_memory();
    disk.write(NEW, OTHER_TEXT);
    replace_whole(&open, NEW, "fn c() {}\n").unwrap();
    save(&open, None).unwrap();
    assert_eq!(create(&open, NEW, NEW_TEXT), Err(already_there(NEW)));
    assert_eq!(held_version(&open), Text::new("fn c() {}\n").version());

    let (created, _disk) = workspace_with_a_new_file();
    assert_eq!(create(&created, NEW, OTHER_TEXT), Err(already_there(NEW)));
    assert_eq!(held_version(&created), Text::new(NEW_TEXT).version());

    let (not_text, disk) = Workspace::in_memory();
    disk.write_bytes(NEW, &[0xff, 0xfe]);
    assert_eq!(create(&not_text, NEW, NEW_TEXT), Err(already_there(NEW)));
    assert_eq!(
        all_nodes(&not_text, NEW),
        Err(Refusal::NotUtf8 { file: file(NEW) })
    );

    let (gone, disk) = Workspace::in_memory();
    disk.write(NEW, OTHER_TEXT);
    replace_whole(&gone, NEW, "fn c() {}\n").unwrap();
    disk.delete(NEW);
    assert_eq!(create(&gone, NEW, NEW_TEXT), Err(already_there(NEW)));
    assert_eq!(held_version(&gone), Text::new("fn c() {}\n").version());
    assert_eq!(disk.read(NEW), None);
}

#[test]
fn a_file_gone_with_nothing_unsaved_can_be_made_again() {
    let (workspace, disk) = workspace_with_a_new_file();
    save(&workspace, None).unwrap();
    disk.delete(NEW);

    create(&workspace, NEW, OTHER_TEXT).unwrap();

    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, false)]));
    save(&workspace, None).unwrap();
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
}

#[test]
fn a_text_that_does_not_parse_is_refused() {
    let (workspace, _disk) = Workspace::in_memory();

    let refused = create(&workspace, NEW, "fn a( {");

    assert_eq!(refused, Err(Refusal::BreaksTheParse));
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    assert_eq!(
        all_nodes(&workspace, NEW),
        Err(Refusal::NoSuchFile { file: file(NEW) })
    );
    create(&workspace, "notes.txt", "fn a( {").unwrap();
}

/// A file that was there may have half a line typed in it. To bring it back is no reason to lose that.
#[test]
fn a_file_is_brought_back_with_a_text_that_does_not_parse() {
    let (workspace, disk) = Workspace::in_memory();
    let request = CreateFileRequest {
        file: file(NEW),
        text: "fn a( {".to_string(),
        author: Author::Person,
    };

    bring_file_back(&workspace, &request).unwrap();

    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, false)]));
    assert_eq!(all_nodes(&workspace, NEW).unwrap().len(), 1);
    assert_eq!(disk.read(NEW), None);
    assert_eq!(
        bring_file_back(&workspace, &request),
        Err(already_there(NEW))
    );
}

#[test]
fn the_text_is_taken_exactly() {
    for text in ["", "\n\n", "a\r\nb"] {
        let (workspace, disk) = Workspace::in_memory();

        create(&workspace, "notes.txt", text).unwrap();
        save(&workspace, None).unwrap();

        assert_eq!(disk.read("notes.txt").as_deref(), Some(text));
    }
}

#[test]
fn save_refuses_a_path_taken_since() {
    let (workspace, disk) = workspace_with_a_new_file();
    disk.write(NEW, OTHER_TEXT);

    let refused = save(&workspace, Some(NEW));

    assert_eq!(refused, Err(changed_on_disk(NEW)));
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, true)]));
    disk.delete(NEW);
    save(&workspace, Some(NEW)).unwrap();
    assert_eq!(disk.read(NEW).as_deref(), Some(NEW_TEXT));
}

#[test]
fn save_never_writes_over_a_file_that_appears_meanwhile() {
    let (workspace, disk) = workspace_with_a_new_file();
    disk.appears_at_next_new_file(NEW, OTHER_TEXT);

    let refused = save(&workspace, Some(NEW));

    assert_eq!(refused, Err(changed_on_disk(NEW)));
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
}

#[test]
fn a_file_that_appears_after_another_was_saved_is_a_save_in_part() {
    let (workspace, disk) = workspace_with_a_new_file();
    disk.write("src/a.rs", OTHER_TEXT);
    replace_whole(&workspace, "src/a.rs", "fn c() {}\n").unwrap();
    disk.appears_at_next_new_file(NEW, OTHER_TEXT);

    let refused = save(&workspace, None);

    assert_eq!(
        refused,
        Err(Refusal::SavedInPart {
            saved: vec![file("src/a.rs")],
            file: file(NEW),
            message: "a file has appeared there".to_string(),
        })
    );
    assert_eq!(disk.read("src/a.rs").as_deref(), Some("fn c() {}\n"));
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, true)]));
}

#[test]
fn the_same_text_appearing_is_a_save() {
    let (workspace, disk) = workspace_with_a_new_file();

    disk.write(NEW, NEW_TEXT);

    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    assert_eq!(save(&workspace, Some(NEW)), Ok(vec![]));
}

#[test]
fn discard_drops_a_new_file() {
    let dropped = [Event::FileDeleted {
        file: file(NEW),
        version: Text::new(NEW_TEXT).version(),
        text: Text::new(NEW_TEXT),
        author: Author::Person,
    }];
    let (workspace, disk) = workspace_with_a_new_file();

    assert_eq!(discard(&workspace, NEW).unwrap(), dropped);

    assert_eq!(
        all_nodes(&workspace, NEW),
        Err(Refusal::NoSuchFile { file: file(NEW) })
    );
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    assert_eq!(disk.read(NEW), None);

    create(&workspace, NEW, NEW_TEXT).unwrap();
    disk.write(NEW, OTHER_TEXT);

    assert_eq!(discard(&workspace, NEW).unwrap(), dropped);

    let version_now = all_nodes(&workspace, NEW).unwrap()[0].id.version;
    assert_eq!(version_now, Text::new(OTHER_TEXT).version());
    assert_eq!(disk.read(NEW).as_deref(), Some(OTHER_TEXT));
}

#[test]
fn a_created_file_gone_after_its_save_follows_the_old_rule() {
    let (workspace, disk) = workspace_with_a_new_file();
    save(&workspace, None).unwrap();
    replace_whole(&workspace, NEW, OTHER_TEXT).unwrap();
    disk.delete(NEW);

    let refused = save(&workspace, Some(NEW));

    assert_eq!(refused, Err(changed_on_disk(NEW)));
    assert_eq!(disk.read(NEW), None);
}

/// `src/x` and `src/x/new.rs` are both made here; the save writes the first, so the second lies
/// beneath a file. It is a new file whose place is taken, and stops nothing else.
#[test]
fn a_new_file_beneath_another_new_file_stops_nothing_else() {
    let (workspace, disk) = Workspace::in_memory();
    create(&workspace, "src/x", "x\n").unwrap();
    create(&workspace, "src/x/new.rs", NEW_TEXT).unwrap();

    let refused = save(&workspace, None);

    assert_eq!(
        refused,
        Err(Refusal::SavedInPart {
            saved: vec![file("src/x")],
            file: file("src/x/new.rs"),
            message: "part of its path is not a folder".to_string(),
        })
    );
    assert_eq!(disk.read("src/x/new.rs"), None);
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/x/new.rs", true)])
    );
    assert_eq!(save(&workspace, None), Err(changed_on_disk("src/x/new.rs")));
    assert_eq!(discard(&workspace, "src/x/new.rs").unwrap().len(), 1);
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}

#[test]
fn a_folder_at_the_path_of_a_new_file_is_a_move() {
    let (workspace, disk) = workspace_with_a_new_file();
    disk.write("src/new.rs/a.rs", OTHER_TEXT);

    assert_eq!(unsaved_files(&workspace), Ok(vec![unsaved(NEW, true)]));
    assert_eq!(save(&workspace, None), Err(changed_on_disk(NEW)));
    assert_eq!(discard(&workspace, NEW).unwrap().len(), 1);
    assert_eq!(unsaved_files(&workspace), Ok(vec![]));
}
