//! What the workspace hears of changes on the disk: one wait for events and for paths told.

mod support;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, Edited, edit_text};
use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::queries::whole_lines::WholeLinesRequest;
use sorcerer_ide::workspace::{Author, Event, FilePath, Refusal, TextEdit, TimeOfTheVersion};
use support::{A_PATH, VERSION_A, VERSION_D, held};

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

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// Opens the file at `path`, as a window does: nodes first, then the lines of its first node.
fn open(workspace: &Workspace, path: &str) {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    let first = nodes(workspace, &request).unwrap()[0].id;
    let request = WholeLinesRequest {
        file: file(path),
        node: held(first),
    };
    open_lines(workspace, &request).unwrap();
}

/// A person types `text` at the very start of the file at `path`, version `version`.
fn type_at_the_start(workspace: &Workspace, path: &str, version: &str, text: &str) {
    try_to_type_at_the_start(workspace, path, version, text).unwrap();
}

fn try_to_type_at_the_start(
    workspace: &Workspace,
    path: &str,
    version: &str,
    text: &str,
) -> Result<Edited, Refusal> {
    let edit = TextEdit {
        file: file(path),
        version: HexStart::parse(version).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: 0..0,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request)
}

fn version_start(text: &str) -> String {
    Text::new(text).version().to_string()[..8].to_string()
}

/// Whether `events` is exactly one change of `path` by the disk, to the text `text`.
fn is_one_change_by_the_disk(events: &[Event], path: &str, text: &str) -> bool {
    matches!(
        events,
        [Event::FileChanged { file: changed, author: Author::Disk, new, .. }]
            if *changed == file(path) && *new == Text::new(text).version()
    )
}

/// The deletion of `path` by the disk, from under a file that held `text`.
fn gone_from_the_disk(path: &str, text: &str) -> Event {
    Event::FileDeleted {
        file: file(path),
        version: Text::new(text).version(),
        author: Author::Disk,
    }
}

/// A person makes a file at `path`.
fn create(workspace: &Workspace, path: &str, text: &str) -> Result<Created, Refusal> {
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request)
}

#[test]
fn a_change_on_disk_is_taken_in_and_announced_once() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.write(A_PATH, &VERSION_D);
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        A_PATH,
        &VERSION_D
    ));

    // Told again with nothing written: the change was kept, so there is nothing to announce.
    disk.tell_changed(A_PATH);
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), []);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
    assert_eq!(announced.take(), []);
}

#[test]
fn a_file_that_is_not_open_is_dropped() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write("src/closed.rs", "fn a() {}\n");
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.write(A_PATH, &VERSION_D);
    disk.tell_changed("src/closed.rs");
    disk.tell_changed(A_PATH);

    // The path of the closed file is passed over, in the same call that looks at the open one.
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        A_PATH,
        &VERSION_D
    ));

    disk.tell_changed("src/closed.rs");
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
    assert_eq!(announced.take(), []);
}

#[test]
fn ten_files_are_ten_commands() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    let paths: Vec<String> = (0..10).map(|number| format!("src/f{number}.rs")).collect();
    for path in &paths {
        disk.write(path, "fn a() {}\n");
        open(&workspace, path);
    }
    for path in &paths {
        disk.write(path, "fn b() {}\n");
        disk.tell_changed(path);
    }

    for path in &paths {
        assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
        assert!(is_one_change_by_the_disk(
            &announced.take(),
            path,
            "fn b() {}\n"
        ));
    }
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
}

#[test]
fn a_path_told_twice_before_a_call_is_looked_at_once() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.write(A_PATH, &VERSION_D);
    disk.tell_changed(A_PATH);
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        A_PATH,
        &VERSION_D
    ));
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
}

#[test]
fn unsaved_edits_are_kept() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "(");
    announced.take();
    disk.write(A_PATH, &VERSION_D);
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    assert_eq!(announced.take(), []);
    let unsaved = UnsavedFile {
        file: file(A_PATH),
        disk_moved: true,
    };
    assert_eq!(unsaved_files(&workspace).unwrap(), [unsaved]);
}

#[test]
fn our_own_save_takes_nothing_in() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "// note\n");
    let request = SaveFileRequest {
        file: Some(file(A_PATH)),
        author: Author::Person,
    };
    save_file(&workspace, &request).unwrap();
    announced.take();
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    assert_eq!(announced.take(), []);
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
}

#[test]
fn a_folder_or_bytes_that_are_not_text_do_not_stop_it() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    for path in ["src/one.rs", "src/two.rs", "src/three.rs"] {
        disk.write(path, "fn a() {}\n");
        open(&workspace, path);
    }
    disk.write_bytes("src/one.rs", &[0xff, 0xfe, 0x00]);
    disk.delete("src/two.rs");
    disk.write("src/two.rs/inner.rs", "fn a() {}\n");
    disk.write("src/three.rs", "fn b() {}\n");
    disk.tell_changed("src/one.rs");
    disk.tell_changed("src/two.rs");
    disk.tell_changed("src/three.rs");

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), []);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), []);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        "src/three.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn a_file_gone_is_announced_as_deleted_by_the_disk() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.delete(A_PATH);
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), [gone_from_the_disk(A_PATH, VERSION_A)]);

    // Told again: the file is closed, so its path is dropped and nothing more is announced.
    disk.tell_changed(A_PATH);
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
    assert_eq!(announced.take(), []);
}

#[test]
fn a_key_that_finds_its_file_gone_announces_it() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.delete(A_PATH);

    let refused = try_to_type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "x");

    assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
    assert_eq!(announced.take(), [gone_from_the_disk(A_PATH, VERSION_A)]);
}

#[test]
fn a_file_gone_under_unsaved_edits_announces_nothing() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "(");
    announced.take();
    disk.delete(A_PATH);
    disk.tell_changed(A_PATH);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    assert_eq!(announced.take(), []);
    let unsaved = UnsavedFile {
        file: file(A_PATH),
        disk_moved: true,
    };
    assert_eq!(unsaved_files(&workspace).unwrap(), [unsaved]);
}

#[test]
fn a_file_made_where_one_went_is_announced_after_the_deletion() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.delete(A_PATH);

    let created = create(&workspace, A_PATH, "fn a() {}\n").unwrap();

    let made = Event::FileCreated {
        file: file(A_PATH),
        version: Text::new("fn a() {}\n").version(),
        author: Author::Person,
    };
    let both = [gone_from_the_disk(A_PATH, VERSION_A), made];
    assert_eq!(created.events, both);
    assert_eq!(announced.take(), both);
}

/// The text does not parse, so nothing is made. The file that went is closed all the same.
#[test]
fn a_refused_create_where_a_file_went_announces_the_deletion() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.delete(A_PATH);

    let refused = create(&workspace, A_PATH, "fn a( {");

    assert_eq!(refused, Err(Refusal::BreaksTheParse));
    assert_eq!(announced.take(), [gone_from_the_disk(A_PATH, VERSION_A)]);
}

#[test]
fn a_rename_onto_a_file_that_went_is_announced_after_the_deletion() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write("src/one.rs", "fn a() {}\n");
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.delete(A_PATH);
    let request = RenameFileRequest {
        file: file("src/one.rs"),
        to: file(A_PATH),
        author: Author::Person,
    };

    let events = rename_file(&workspace, &request).unwrap();

    let renamed = Event::FileRenamed {
        from: file("src/one.rs"),
        to: file(A_PATH),
        author: Author::Person,
    };
    let both = [gone_from_the_disk(A_PATH, VERSION_A), renamed];
    assert_eq!(events, both);
    assert_eq!(announced.take(), both);
}

/// The discard is refused, as there is no text to take, but it closes the file, edits and all.
#[test]
fn a_discard_that_finds_its_file_gone_announces_it() {
    for typed in ["", "// note\n"] {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(A_PATH, VERSION_A);
        open(&workspace, A_PATH);
        type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), typed);
        announced.take();
        disk.delete(A_PATH);
        let request = DiscardEditsRequest {
            file: file(A_PATH),
            author: Author::Person,
        };

        let refused = discard_edits(&workspace, &request);

        assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
        let held = format!("{typed}{VERSION_A}");
        assert_eq!(announced.take(), [gone_from_the_disk(A_PATH, &held)]);
    }
}
