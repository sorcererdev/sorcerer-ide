//! What the workspace does once it is told that the disk may have changed: one wait for events and for
//! that hint, and a round of looks at the files it holds.

mod support;

use std::panic::{AssertUnwindSafe, catch_unwind};

use sorcerer_ide::kernel::hash::Version;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, Edited, edit_text};
use sorcerer_ide::workspace::commands::look_again::look_again;
use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::queries::whole_lines::WholeLinesRequest;
use sorcerer_ide::workspace::{Author, Event, FilePath, Refusal, TextEdit, TimeOfTheVersion};
use support::{A_PATH, VERSION_A, VERSION_D, held};

#[test]
fn a_hint_wakes_the_wait() {
    let (_workspace, disk, announced) = Workspace::in_memory_announcing();

    disk.tell_something_changed();

    let heard = announced.wait().unwrap();
    assert_eq!(heard.events, Vec::<Event>::new());
    assert!(heard.disk_changed);
}

#[test]
fn two_hints_wake_the_wait_once() {
    let (_workspace, disk, announced) = Workspace::in_memory_announcing();

    disk.tell_something_changed();
    disk.tell_something_changed();

    assert!(announced.wait().unwrap().disk_changed);
    announced.end();
    assert_eq!(announced.wait(), None);
}

#[test]
fn events_and_a_hint_come_in_one_wait() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    let request = CreateFileRequest {
        file: FilePath::new("src/one.rs").unwrap(),
        text: "fn a() {}\n".to_string(),
        author: Author::Person,
    };
    let created = create_file(&workspace, &request).unwrap();

    disk.tell_something_changed();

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

/// Has the core take in all that it was told of, and gives what was announced since the last time.
fn taken_in(workspace: &Workspace, announced: &Announced) -> Vec<Event> {
    while take_in_from_disk(workspace) == Ok(MoreWaits::Yes) {}
    announced.take()
}

/// Version A at its path, open.
fn over_version_a() -> (Workspace, TestDisk, Announced) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    (workspace, disk, announced)
}

/// Version A, open, once its file went from the disk and the core was told.
fn version_a_gone() -> (Workspace, TestDisk, Announced) {
    let (workspace, disk, announced) = over_version_a();
    disk.delete(A_PATH);
    disk.tell_something_changed();
    let gone = [gone_from_the_disk(A_PATH, VERSION_A)];
    assert_eq!(taken_in(&workspace, &announced), gone);
    (workspace, disk, announced)
}

/// Puts `text` at the path of version A, and tells the core.
fn back_with(disk: &TestDisk, text: &str) {
    disk.write(A_PATH, text);
    disk.tell_something_changed();
}

/// What each of `events` says of the text at a path, such as `change 1 by Disk: 5613ed51 to 9ae981a5`
/// or `gone by Disk: 5613ed51`.
fn in_short(events: &[Event]) -> Vec<String> {
    let start = |version: Version| version.to_string()[..8].to_string();
    let said = events.iter().map(|event| match event {
        Event::FileChanged {
            old,
            new,
            author,
            number,
            ..
        } => {
            let (number, old, new) = (number.get(), start(*old), start(*new));
            format!("change {number} by {author:?}: {old} to {new}")
        }
        Event::FileDeleted {
            version, author, ..
        } => format!("gone by {author:?}: {}", start(*version)),
        other => panic!("not of a text: {other:?}"),
    });
    said.collect()
}

/// The change `number` by the disk, from the text `old` to the text `new`, as `in_short` says it.
fn change_by_the_disk(number: u64, old: &str, new: &str) -> String {
    let (old, new) = (version_start(old), version_start(new));
    format!("change {number} by Disk: {old} to {new}")
}

#[test]
fn a_change_on_disk_is_taken_in_and_announced_once() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.write(A_PATH, &VERSION_D);
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        A_PATH,
        &VERSION_D
    ));

    // Told again with nothing written: the change was kept, so there is nothing to announce.
    disk.tell_something_changed();
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), []);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
    assert_eq!(announced.take(), []);
}

#[test]
fn one_hint_has_every_held_file_looked_at_once_in_path_order() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    let paths: Vec<String> = (0..10).map(|number| format!("src/f{number}.rs")).collect();
    for path in &paths {
        disk.write(path, "fn a() {}\n");
        open(&workspace, path);
    }
    for path in &paths {
        disk.write(path, "fn b() {}\n");
    }
    disk.tell_something_changed();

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
fn two_hints_before_a_round_make_one_round() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    open(&workspace, A_PATH);
    disk.write(A_PATH, &VERSION_D);
    disk.tell_something_changed();
    disk.tell_something_changed();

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
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    assert_eq!(announced.take(), []);
    let unsaved = UnsavedFile {
        file: file(A_PATH),
        disk_moved: true,
    };
    assert_eq!(unsaved_files(&workspace).unwrap(), [unsaved]);
}

#[test]
fn our_own_save_is_a_round_that_announces_nothing() {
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
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));

    assert_eq!(announced.take(), []);
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
}

#[test]
fn a_folder_or_bytes_that_are_not_text_do_not_stop_it() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    for path in ["src/a.rs", "src/b.rs", "src/c.rs"] {
        disk.write(path, "fn a() {}\n");
        open(&workspace, path);
    }
    disk.write_bytes("src/a.rs", &[0xff, 0xfe, 0x00]);
    disk.delete("src/b.rs");
    disk.write("src/b.rs/inner.rs", "fn a() {}\n");
    disk.write("src/c.rs", "fn b() {}\n");
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert_eq!(announced.take(), []);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    let gone = [gone_from_the_disk("src/b.rs", "fn a() {}\n")];
    assert_eq!(announced.take(), gone);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        "src/c.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn a_file_gone_is_announced_as_deleted_by_the_disk() {
    let (workspace, disk, announced) = over_version_a();
    disk.delete(A_PATH);
    disk.tell_something_changed();

    let gone = [gone_from_the_disk(A_PATH, VERSION_A)];
    assert_eq!(taken_in(&workspace, &announced), gone);

    // Told again: the file is still not there, so nothing more is announced.
    disk.tell_something_changed();
    assert_eq!(taken_in(&workspace, &announced), []);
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
    disk.tell_something_changed();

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

// --- A file that comes back ------------------------------------------------------------------------

#[test]
fn a_file_back_with_the_same_text_is_one_change_with_no_edits() {
    let (workspace, disk, announced) = version_a_gone();
    back_with(&disk, VERSION_A);

    let events = taken_in(&workspace, &announced);

    let back = change_by_the_disk(1, VERSION_A, VERSION_A);
    assert_eq!(in_short(&events), [back]);
    assert!(matches!(&events[0], Event::FileChanged { edits, .. } if edits.is_empty()));
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
}

#[test]
fn a_file_back_with_another_text_is_one_change_from_the_text_that_went() {
    let (workspace, disk, announced) = over_version_a();
    back_with(&disk, &VERSION_D);
    let first = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [first]);
    disk.delete(A_PATH);
    disk.tell_something_changed();
    let gone = [gone_from_the_disk(A_PATH, &VERSION_D)];
    assert_eq!(taken_in(&workspace, &announced), gone);

    back_with(&disk, VERSION_A);
    let events = taken_in(&workspace, &announced);

    let second = change_by_the_disk(2, &VERSION_D, VERSION_A);
    assert_eq!(in_short(&events), [second]);
    assert!(matches!(&events[0], Event::FileChanged { edits, .. } if !edits.is_empty()));
}

#[test]
fn a_file_that_went_is_refused_as_no_such_file_and_told_again_announces_nothing() {
    let (workspace, disk, announced) = version_a_gone();

    let typed = try_to_type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "x");
    let read = file_text(&workspace, &file(A_PATH));
    disk.tell_something_changed();

    assert_eq!(typed, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
    assert_eq!(read, Err(Refusal::NoSuchFile { file: file(A_PATH) }));
    assert_eq!(taken_in(&workspace, &announced), []);
}

#[test]
fn a_command_that_finds_the_file_back_announces_the_disks_change_before_its_own() {
    let (workspace, disk, announced) = version_a_gone();
    disk.write(A_PATH, VERSION_A);

    type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "// note\n");

    let typed = format!("// note\n{VERSION_A}");
    let (old, new) = (version_start(VERSION_A), version_start(&typed));
    let both = [
        change_by_the_disk(1, VERSION_A, VERSION_A),
        format!("change 2 by Person: {old} to {new}"),
    ];
    assert_eq!(in_short(&announced.take()), both);
}

#[test]
fn a_query_that_finds_the_file_back_keeps_nothing_and_the_look_announces_once() {
    let (workspace, disk, announced) = version_a_gone();
    disk.write(A_PATH, &VERSION_D);

    for _ in 0..2 {
        let read = file_text(&workspace, &file(A_PATH)).unwrap();
        assert_eq!(read.text, *VERSION_D);
        assert_eq!(read.last_change.number_or_zero(), 1);
    }
    assert_eq!(announced.take(), []);

    disk.tell_something_changed();
    let back = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [back]);
    disk.tell_something_changed();
    assert_eq!(taken_in(&workspace, &announced), []);
}

#[test]
fn gone_back_and_gone_again_goes_on_from_each_text() {
    let (workspace, disk, announced) = version_a_gone();

    back_with(&disk, &VERSION_D);
    let first = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [first]);
    disk.delete(A_PATH);
    disk.tell_something_changed();
    let gone = [gone_from_the_disk(A_PATH, &VERSION_D)];
    assert_eq!(taken_in(&workspace, &announced), gone);
    back_with(&disk, VERSION_A);

    let second = change_by_the_disk(2, &VERSION_D, VERSION_A);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [second]);
}

#[test]
fn a_folder_where_a_file_was_is_a_file_gone_and_the_file_again_is_a_change() {
    let (workspace, disk, announced) = over_version_a();
    let inside = format!("{A_PATH}/inside.rs");
    disk.delete(A_PATH);
    disk.write(&inside, "fn a() {}\n");

    let refused = try_to_type_at_the_start(&workspace, A_PATH, &version_start(VERSION_A), "x");

    assert_eq!(refused, Err(Refusal::a_folder(&file(A_PATH))));
    let gone = [gone_from_the_disk(A_PATH, VERSION_A)];
    assert_eq!(announced.take(), gone);
    disk.tell_something_changed();
    assert_eq!(taken_in(&workspace, &announced), []);

    disk.delete(&inside);
    back_with(&disk, &VERSION_D);
    let back = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [back]);
}

#[test]
fn a_file_deleted_here_and_made_by_another_program_is_one_change_by_the_disk() {
    let (workspace, disk, announced) = over_version_a();
    let every_node = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    let request = DeleteFileRequest {
        file: file(A_PATH),
        node: held(nodes(&workspace, &every_node).unwrap()[0].id),
        author: Author::Person,
    };
    delete_file(&workspace, &request).unwrap();
    let gone = format!("gone by Person: {}", version_start(VERSION_A));
    assert_eq!(in_short(&announced.take()), [gone]);

    back_with(&disk, &VERSION_D);

    let back = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [back]);
}

/// The file made here is another one: once it is dropped, what another program puts at the path is a
/// change from its text, and not from version A.
#[test]
fn a_file_made_here_where_one_went_drops_what_was_set_aside() {
    let (workspace, disk, announced) = version_a_gone();
    create(&workspace, A_PATH, "fn a() {}\n").unwrap();
    let request = DiscardEditsRequest {
        file: file(A_PATH),
        author: Author::Person,
    };
    discard_edits(&workspace, &request).unwrap();
    announced.take();

    back_with(&disk, &VERSION_D);

    let back = change_by_the_disk(1, "fn a() {}\n", &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [back]);
}

/// The renamed file was not open, and is not after the rename. So nothing is held at its new path.
#[test]
fn a_file_renamed_to_where_one_went_drops_what_was_set_aside() {
    let (workspace, disk, announced) = version_a_gone();
    disk.write("src/one.rs", "fn a() {}\n");
    let request = RenameFileRequest {
        file: file("src/one.rs"),
        to: file(A_PATH),
        author: Author::Person,
    };
    rename_file(&workspace, &request).unwrap();
    announced.take();

    disk.tell_something_changed();

    assert_eq!(taken_in(&workspace, &announced), []);
}

/// A rename by another program is a file that goes. Nobody holds the one at the new path, so nothing is told
/// of it, and the old path has its history when a file is put there again.
#[test]
fn a_file_renamed_on_the_disk_is_gone_from_its_old_path_until_it_is_put_back() {
    let (workspace, disk, announced) = over_version_a();
    disk.delete(A_PATH);
    disk.write("src/b.rs", VERSION_A);
    disk.tell_something_changed();
    let gone = [gone_from_the_disk(A_PATH, VERSION_A)];
    assert_eq!(taken_in(&workspace, &announced), gone);

    back_with(&disk, &VERSION_D);

    let back = change_by_the_disk(1, VERSION_A, &VERSION_D);
    assert_eq!(in_short(&taken_in(&workspace, &announced)), [back]);
}

#[test]
fn an_id_read_before_the_file_went_is_good_when_the_same_text_is_back() {
    let (workspace, disk, announced) = over_version_a();
    let functions = NodesRequest {
        file: file(A_PATH),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let read_before = nodes(&workspace, &functions).unwrap()[0].id;
    disk.delete(A_PATH);
    disk.tell_something_changed();
    taken_in(&workspace, &announced);
    back_with(&disk, VERSION_A);
    taken_in(&workspace, &announced);

    let request = WholeLinesRequest {
        file: file(A_PATH),
        node: held(read_before),
    };

    assert!(open_lines(&workspace, &request).is_ok());
}

// --- Rounds ----------------------------------------------------------------------------------------

/// Each of `paths` open, holding `fn a() {}`.
fn over_files(paths: &[&str]) -> (Workspace, TestDisk, Announced) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    for path in paths {
        disk.write(path, "fn a() {}\n");
        open(&workspace, path);
    }
    (workspace, disk, announced)
}

/// Has the core look until nothing is left, and gives how many looks that took.
fn looks_until_none_is_left(workspace: &Workspace) -> usize {
    std::iter::repeat_with(|| take_in_from_disk(workspace))
        .take_while(|more| *more == Ok(MoreWaits::Yes))
        .count()
}

#[test]
fn a_changed_file_nobody_told_of_is_found_at_the_next_hint() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs"]);
    disk.write("src/b.rs", "fn b() {}\n");
    assert_eq!(taken_in(&workspace, &announced), []);

    // What the hint is of is a file that nobody has open.
    disk.write("src/closed.rs", "fn c() {}\n");
    disk.tell_something_changed();

    let events = taken_in(&workspace, &announced);
    assert!(is_one_change_by_the_disk(
        &events,
        "src/b.rs",
        "fn b() {}\n"
    ));
}

/// `src/a.rs` was looked at already when it changes again, so only another round finds that.
#[test]
fn a_hint_during_a_round_makes_one_more_round() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs", "src/c.rs"]);
    disk.tell_something_changed();
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    disk.write("src/a.rs", "fn b() {}\n");
    disk.tell_something_changed();

    assert_eq!(looks_until_none_is_left(&workspace), 2 + 3);
    assert!(is_one_change_by_the_disk(
        &announced.take(),
        "src/a.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn many_hints_during_a_round_make_one_more_round_not_many() {
    let (workspace, disk, _announced) = over_files(&["src/a.rs", "src/b.rs", "src/c.rs"]);
    disk.tell_something_changed();
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));

    for _ in 0..1000 {
        disk.tell_something_changed();
    }

    assert_eq!(looks_until_none_is_left(&workspace), 2 + 3);
}

/// A program that writes without pause gives a hint before every look. Each file still has its turn.
#[test]
fn a_hint_before_every_look_leaves_no_file_out() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs", "src/c.rs"]);
    disk.write("src/c.rs", "fn b() {}\n");

    for _ in 0..3 {
        disk.tell_something_changed();
        assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    }

    assert!(is_one_change_by_the_disk(
        &announced.take(),
        "src/c.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn a_round_ends_and_its_looks_give_no_hint() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs"]);
    disk.tell_something_changed();
    assert!(announced.wait().unwrap().disk_changed);

    assert_eq!(looks_until_none_is_left(&workspace), 2);

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
    announced.end();
    assert_eq!(announced.wait(), None);
}

#[test]
fn a_look_that_panics_does_not_stop_the_round_nor_come_again() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs", "src/c.rs"]);
    disk.write("src/a.rs", "fn b() {}\n");
    disk.write("src/c.rs", "fn b() {}\n");
    disk.panic_when_read("src/b.rs");
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    let looked = catch_unwind(AssertUnwindSafe(|| take_in_from_disk(&workspace)));
    assert!(looked.is_err());
    assert_eq!(looks_until_none_is_left(&workspace), 1);

    let changed = change_by_the_disk(1, "fn a() {}\n", "fn b() {}\n");
    assert_eq!(in_short(&announced.take()), [changed.clone(), changed]);
}

/// `src/b.rs` went and was set aside. After the round began a file that nobody has open is renamed to
/// its path, so nothing is held there any more.
#[test]
fn a_file_no_longer_held_has_nothing_taken_in() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs"]);
    disk.delete("src/b.rs");
    disk.write("src/c.rs", "fn c() {}\n");
    disk.tell_something_changed();
    taken_in(&workspace, &announced);
    disk.tell_something_changed();
    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::Yes));
    let request = RenameFileRequest {
        file: file("src/c.rs"),
        to: file("src/b.rs"),
        author: Author::Person,
    };
    rename_file(&workspace, &request).unwrap();
    announced.take();
    disk.write("src/b.rs", "fn d() {}\n");

    assert_eq!(looks_until_none_is_left(&workspace), 1);

    assert_eq!(announced.take(), []);
}

#[test]
fn a_hint_with_nothing_held_looks_at_nothing() {
    let (workspace, disk, _announced) = over_files(&[]);
    disk.tell_something_changed();

    assert_eq!(take_in_from_disk(&workspace), Ok(MoreWaits::No));
}

#[test]
fn look_again_wakes_the_wait_and_a_round_follows() {
    let (workspace, disk, announced) = over_files(&["src/a.rs", "src/b.rs"]);
    disk.write("src/b.rs", "fn b() {}\n");

    look_again(&workspace).unwrap();

    let heard = announced.wait().unwrap();
    assert_eq!((heard.events, heard.disk_changed), (vec![], true));
    let events = taken_in(&workspace, &announced);
    assert!(is_one_change_by_the_disk(
        &events,
        "src/b.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn look_again_is_refused_once_the_workspace_is_closed() {
    let (workspace, _disk, _announced) = over_files(&[]);
    let request = CloseWorkspaceRequest {
        unsaved: Unsaved::Refuse,
    };
    close_workspace(&workspace, &request).unwrap();

    assert_eq!(look_again(&workspace), Err(Refusal::Closed));
    assert_eq!(take_in_from_disk(&workspace), Err(Refusal::Closed));
}
