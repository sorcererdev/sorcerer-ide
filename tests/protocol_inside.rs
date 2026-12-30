//! `Inside`: what is in the folders and the files that a window names, each answered for itself.

mod support;

use std::sync::{Arc, Mutex};

use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireEntry, WireFileInside, WireFolder, WirePlace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::definitions_in::{DefinitionsIn, definitions_in};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::folder::folder;
use sorcerer_ide::workspace::{Author, FilePath, FolderPath, TextEdit, TimeOfTheVersion};
use support::watched_core::WatchedCore;
use support::{A_PATH, VERSION_A};

fn asking(folders: &[&str], files: &[&str]) -> Request {
    let owned = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
    Request::Inside {
        folders: owned(folders),
        files: owned(files),
    }
}

fn inside(
    core: &WatchedCore,
    folders: &[&str],
    files: &[&str],
) -> (Vec<WireFolder>, Vec<WireFileInside>) {
    match answer(&core.protocol, asking(folders, files)) {
        Reply::Ok(Answer::Inside { folders, files }) => (folders, files),
        other => panic!("expected what is inside, got {other:?}"),
    }
}

fn file_inside(core: &WatchedCore, file: &str) -> WireFileInside {
    inside(core, &[], &[file]).1.remove(0)
}

fn names(folder: &WireFolder) -> Vec<String> {
    let entries = folder.entries.iter();
    entries
        .map(|entry| format!("{} {}", entry.is, entry.name))
        .collect()
}

/// Each definition as `fn now 35-37`.
fn definitions(inside: &WireFileInside) -> Vec<String> {
    let definitions = inside.definitions.iter();
    definitions
        .map(|found| {
            let (first, last) = found.lines;
            format!("{} {} {first}-{last}", found.word, found.name)
        })
        .collect()
}

#[test]
fn inside_gives_each_folder_and_each_file_that_was_named() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write(
        "src/lib.rs",
        "/// Says a.\nfn a() {}\n\nmod b {\n    fn c() {}\n}\n",
    );
    disk.write("target/a.o", "");
    disk.ignore("target");

    let (folders, files) = inside(&core, &["", "src"], &["src/lib.rs"]);

    assert_eq!(names(&folders[0]), ["folder src", "folder target"]);
    let ignored: Vec<bool> = folders[0].entries.iter().map(|it| it.ignored).collect();
    assert_eq!(ignored, [false, true]);
    assert_eq!(names(&folders[1]), ["folder platform", "file lib.rs"]);
    assert_eq!((folders[1].path.as_str(), folders[1].more), ("src", 0));
    assert_eq!(files[0].is, "listed");
    assert_eq!(
        definitions(&files[0]),
        ["fn a 1-2", "mod b 4-6", "fn c 5-5"]
    );
}

#[test]
fn a_folder_that_went_is_gone_and_the_others_are_given() {
    let core = WatchedCore::in_memory();

    let (folders, files) = inside(&core, &["old", "src", A_PATH], &["old/a.rs", A_PATH]);

    let folders: Vec<&str> = folders.iter().map(|folder| &*folder.is).collect();
    assert_eq!(folders, ["gone", "there", "gone"]);
    let files: Vec<&str> = files.iter().map(|file| &*file.is).collect();
    assert_eq!(files, ["gone", "listed"]);
}

#[test]
fn a_definition_of_inside_is_added_by_its_node() {
    let core = WatchedCore::in_memory();
    let inside = file_inside(&core, A_PATH);
    let mut found = inside.definitions.into_iter();
    let now = found.find(|found| found.name == "now").unwrap();

    let request = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: Some(now.node),
        at: None,
        place: WirePlace::Bottom,
    };
    let Reply::Ok(Answer::BlockAdded { block, .. }) = answer(&core.protocol, request) else {
        panic!("the definition is added");
    };

    assert!(block.text.contains("fn now(&self)"), "{}", block.text);
}

#[test]
fn a_file_that_does_not_parse_says_so() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("a.rs", "fn a( {}\n");

    let inside = file_inside(&core, "a.rs");

    assert_eq!((&*inside.is, inside.reason), ("does_not_parse", None));
    assert!(inside.definitions.is_empty());
}

#[test]
fn a_long_file_and_one_of_json_are_not_read() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("long.rs", &"fn a() {}\n".repeat(200_001));
    disk.write("a.json", "{}\n");

    for file in ["long.rs", "a.json"] {
        assert_eq!(file_inside(&core, file).is, "has_none", "{file}");
        assert_eq!(disk.reads_of(file), 0, "{file}");
    }
    assert_eq!(file_inside(&core, "gone.json").is, "gone");
}

#[test]
fn a_held_file_is_listed_as_it_is_held() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("a.rs", "fn a() {}\n");
    type_at_the_start(&core.workspace, "a.rs", "fn typed() {}\n");
    let reads = disk.reads_of("a.rs");

    let inside = file_inside(&core, "a.rs");

    assert_eq!(definitions(&inside), ["fn typed 1-1", "fn a 2-2"]);
    assert_eq!(disk.reads_of("a.rs"), reads);
}

fn type_at_the_start(workspace: &Workspace, path: &str, text: &str) {
    let file = FilePath::new(path).unwrap();
    let version = file_text(workspace, &file).unwrap().version.to_string();
    let edit = TextEdit {
        version: HexStart::parse(&version).unwrap(),
        time: TimeOfTheVersion::Latest,
        file,
        range: 0..0,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

/// Of a file whose bytes are no text it is said too, and why.
#[test]
fn a_path_outside_the_root_is_refused_for_itself() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write_bytes("picture.rs", &[0xff, 0xfe]);

    let (folders, files) = inside(&core, &["../b", ".git", "src"], &["/a.rs", "picture.rs"]);

    let folders = folders.iter().map(|it| (&*it.is, it.reason.is_some()));
    let refused = ("refused", true);
    assert_eq!(
        folders.collect::<Vec<_>>(),
        [refused, refused, ("there", false)]
    );
    let files = files.iter().map(|it| (&*it.is, it.reason.is_some()));
    assert_eq!(files.collect::<Vec<_>>(), [refused, refused]);
}

#[test]
fn more_than_256_paths_are_refused() {
    let core = WatchedCore::in_memory();
    let of = |folders: usize| asking(&vec!["src"; folders], &[A_PATH; 100]);

    let most = answer(&core.protocol, of(156));
    let one_more = answer(&core.protocol, of(157));

    assert!(matches!(most, Reply::Ok(Answer::Inside { .. })));
    let Reply::Refused(refusal) = one_more else {
        panic!("257 paths are too many");
    };
    assert_eq!(refusal.reason, "too_many_paths");
}

/// Ten files of 60,000 bytes are more work than one reply may be. The window asks again for what is not in it.
#[test]
fn what_it_has_not_come_to_is_not_in_the_reply_and_is_when_it_is_asked_again() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    let mut left: Vec<String> = (0..10).map(|number| format!("{number}.rs")).collect();
    for file in &left {
        disk.write(file, &"fn a() {}\n".repeat(6_000));
    }

    let mut replies = Vec::new();
    while !left.is_empty() {
        let asked: Vec<&str> = left.iter().map(String::as_str).collect();
        let (folders, files) = inside(&core, &["", "src"], &asked);
        assert_eq!(folders.len(), 2, "the folders come first");
        assert!(files.iter().all(|file| file.is == "listed"));
        let given: Vec<String> = files.into_iter().map(|file| file.file).collect();
        assert_eq!(given, left[..given.len()], "in the order that was asked");
        replies.push(given.len());
        left.drain(..given.len());
    }

    assert!(replies.len() > 1 && replies[0] > 1, "{replies:?}");
}

/// So a path that takes long is given at last, and none is asked for ever.
#[test]
fn the_first_path_is_always_in_the_reply() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("long.rs", &"fn a() {}\n".repeat(60_000));
    disk.write("b.rs", "fn b() {}\n");

    let (_, files) = inside(&core, &[], &["long.rs", "b.rs"]);

    let files: Vec<&str> = files.iter().map(|file| &*file.file).collect();
    assert_eq!(files, ["long.rs"]);
}

/// None of them is parsed.
#[test]
fn long_files_that_have_no_definitions_are_no_work() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    let long = "1\n".repeat(400_000);
    disk.write("a.json", &long);
    disk.write("b.json", &long);

    let (_, files) = inside(&core, &[], &["a.json", "b.json", A_PATH]);

    assert_eq!(files.len(), 3);
}

/// A tree that opens again asks for each of its open files again, and one of 2 MB takes 150 ms to parse.
#[test]
fn a_file_that_did_not_change_since_the_repository_was_read_is_not_read_again() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("broken.rs", "fn a( {}\n");
    let files = [A_PATH, "broken.rs"];
    let before = inside(&core, &[], &files).1;
    read_the_repository(&core.definitions, |_| {}).unwrap();
    let reads = files.map(|file| disk.reads_of(file));

    assert_eq!(inside(&core, &[], &files).1, before);
    assert_eq!(files.map(|file| disk.reads_of(file)), reads);
}

#[test]
fn a_file_that_changed_since_the_repository_was_read_is_given_as_it_is_now() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write("a.rs", "fn a() {}\n");
    disk.write("b.rs", "fn b() {}\n");
    disk.write("c.rs", "fn c() {}\n");
    read_the_repository(&core.definitions, |_| {}).unwrap();

    disk.write("a.rs", "\nfn other() {}\n");
    type_at_the_start(&core.workspace, "b.rs", "fn typed() {}\n");
    disk.delete("c.rs");

    let files = inside(&core, &[], &["a.rs", "b.rs", "c.rs"]).1;
    assert_eq!(definitions(&files[0]), ["fn other 2-2"]);
    assert_eq!(definitions(&files[1]), ["fn typed 1-1", "fn b 2-2"]);
    assert_eq!(files[2].is, "gone");
}

/// Then nothing is parsed, but the definitions are still to be written and read.
#[test]
fn many_definitions_are_work_also_where_nothing_is_parsed() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    let files = ["a.rs", "b.rs", "c.rs"];
    for file in files {
        disk.write(file, &"fn a() {}\n".repeat(12_000));
    }
    read_the_repository(&core.definitions, |_| {}).unwrap();

    let given = inside(&core, &[], &files).1;

    assert_eq!(given.len(), 2);
}

#[test]
fn it_is_read_and_written_as_json() {
    let request = r#"{"ask":"inside","folders":["","src"],"files":["src/lib.rs"]}"#;
    let read: Request = serde_json::from_str(request).unwrap();
    assert_eq!(read, asking(&["", "src"], &["src/lib.rs"]));

    let link = WireEntry {
        name: "shared".to_string(),
        is: "link".to_string(),
        ignored: false,
        leads_to: Some("../shared".to_string()),
    };
    let written = serde_json::to_string(&link).unwrap();
    let expected = r#"{"name":"shared","is":"link","ignored":false,"leads_to":"../shared"}"#;
    assert_eq!(written, expected);
}

/// `create_file` parses the text of the new file while it holds the lock that every command takes. What `inside` calls is
/// called from there: if it took that lock the test would hang.
#[test]
fn inside_is_answered_while_a_command_holds_the_lock() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let workspace = Arc::new(workspace);
    disk.write(A_PATH, VERSION_A);
    let found = Arc::new(Mutex::new(None));
    let (asked, answered) = (Arc::clone(&workspace), Arc::clone(&found));
    parses.during_the_next(move || {
        let folder = folder(&asked, &FolderPath::root()).unwrap().unwrap();
        let file = definitions_in(&asked, &FilePath::new(A_PATH).unwrap(), 2_000_000).unwrap();
        *answered.lock().unwrap() = Some((folder, file));
    });

    let request = CreateFileRequest {
        file: FilePath::new("new.rs").unwrap(),
        text: "fn new() {}\n".to_string(),
        author: Author::Person,
    };
    create_file(&workspace, &request).unwrap();

    let (folder, file) = found.lock().unwrap().take().unwrap();
    assert_eq!(folder.entries.len(), 1);
    assert!(matches!(file, DefinitionsIn::Listed(definitions) if definitions.len() == 5));
}
