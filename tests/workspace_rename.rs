//! `rename_file` in `workspace` (§5.8): a file gets a new path on the disk at once, never in place
//! of another file; an open file keeps its unsaved edits and the ids its author read; and the disk
//! is touched only when every refusal has been ruled out.

mod support;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{
    Author, Beside, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal, short_id,
};
use support::{AGREE_TEST, CLOCK_A, CLOCK_D, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, held};

const A: &str = "src/a.rs";
const B: &str = "src/b.rs";
const A_TEXT: &str = "fn a() {}\n";
/// The text of `src/a.rs` after an edit.
const EDITED: &str = "fn a() { 1; }\n";
/// The text of a file that is not ours to replace.
const OTHER_TEXT: &str = "fn b() {}\n";

/// Nodes of version A of `tests/clock.rs`, by their position.
const SYSTEM_CLOCK_USE: usize = 36;
const SECOND_TEST: usize = 113;
const THIRD_TEST: usize = 188;

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn workspace_with(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

/// `src/a.rs` on the disk, and open with an unsaved edit.
fn workspace_with_an_unsaved_edit() -> (Workspace, TestDisk) {
    let (workspace, disk) = workspace_with(A, A_TEXT);
    replace_whole(&workspace, A, EDITED);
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

fn read(workspace: &Workspace, path: &str, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node,
    };
    read_node(workspace, &request)
}

/// The id of the file's own node as it is now, as an author holds it.
fn whole(workspace: &Workspace, path: &str) -> HeldNode {
    held(all_nodes(workspace, path).unwrap()[0].id)
}

/// The whole text as the workspace holds it.
fn text_now(workspace: &Workspace, path: &str) -> String {
    let node = whole(workspace, path);
    read(workspace, path, node).unwrap().text
}

fn replace(workspace: &Workspace, path: &str, node: HeldNode, text: &str) -> Vec<Event> {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap().events
}

fn replace_whole(workspace: &Workspace, path: &str, text: &str) {
    replace(workspace, path, whole(workspace, path), text);
}

fn create(workspace: &Workspace, path: &str, text: &str) {
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request).unwrap();
}

fn delete(workspace: &Workspace, path: &str, node: HeldNode) {
    let request = DeleteNodeRequest {
        file: file(path),
        node,
        author: Author::Person,
    };
    delete_node(workspace, &request).unwrap();
}

fn save(workspace: &Workspace) -> Vec<Event> {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap()
}

fn rename(workspace: &Workspace, from: &str, to: &str) -> Result<Vec<Event>, Refusal> {
    let request = RenameFileRequest {
        file: file(from),
        to: file(to),
        author: Author::Person,
    };
    rename_file(workspace, &request)
}

fn discard(workspace: &Workspace, path: &str) {
    let request = DiscardEditsRequest {
        file: file(path),
        author: Author::Person,
    };
    discard_edits(workspace, &request).unwrap();
}

fn renamed(from: &str, to: &str) -> Event {
    Event::FileRenamed {
        from: file(from),
        to: file(to),
        author: Author::Person,
    }
}

fn no_such_file(path: &str) -> Refusal {
    Refusal::NoSuchFile { file: file(path) }
}

fn already_there(path: &str) -> Refusal {
    Refusal::AlreadyThere { file: file(path) }
}

fn assert_unsaved(workspace: &Workspace, expected: &[(&str, bool)]) {
    let expected = expected
        .iter()
        .map(|&(path, disk_moved)| UnsavedFile {
            file: file(path),
            disk_moved,
        })
        .collect();
    assert_eq!(unsaved_files(workspace), Ok(expected));
}

#[test]
fn step_5_of_the_example() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let version_a = all_nodes(&workspace, CLOCK_PATH).unwrap();
    let insert = InsertNodeRequest {
        file: file(CLOCK_PATH),
        beside: Beside::After(held(version_a[SECOND_TEST].id)),
        text: AGREE_TEST.to_string(),
        author: Author::Person,
    };
    insert_node(&workspace, &insert).unwrap();
    create(&workspace, SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
    for position in [THIRD_TEST, SYSTEM_CLOCK_USE] {
        delete(&workspace, CLOCK_PATH, held(version_a[position].id));
    }
    save(&workspace);

    let events = rename(&workspace, CLOCK_PATH, "tests/fixed_clock.rs");

    assert_eq!(
        events,
        Ok(vec![renamed(CLOCK_PATH, "tests/fixed_clock.rs")])
    );
    assert_eq!(disk.read(CLOCK_PATH), None);
    assert_eq!(disk.read("tests/fixed_clock.rs").as_deref(), Some(CLOCK_D));
    let second_test = all_nodes(&workspace, "tests/fixed_clock.rs").unwrap()[103].id;
    assert_eq!(short_id(&second_test), "103@9b0ae4ec.5ba67b5e");
    for id in [second_test, version_a[SECOND_TEST].id] {
        let now = read(&workspace, "tests/fixed_clock.rs", held(id)).unwrap();
        assert_eq!(now.id, second_test);
        assert!(
            now.text
                .starts_with("fn a_clock_can_be_shared_between_threads()")
        );
    }
    assert_eq!(
        all_nodes(&workspace, CLOCK_PATH),
        Err(no_such_file(CLOCK_PATH))
    );
    assert_unsaved(&workspace, &[]);
}

#[test]
fn unsaved_edits_stay_unsaved() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
    assert_unsaved(&workspace, &[(B, false)]);
    assert_eq!(text_now(&workspace, B), EDITED);
    assert_eq!(save(&workspace).len(), 1);
    assert_eq!(disk.read(B).as_deref(), Some(EDITED));
    assert_eq!(disk.read(A), None);
}

#[test]
fn a_file_never_saved_is_renamed_in_the_core() {
    let (workspace, disk) = Workspace::in_memory();
    create(&workspace, A, A_TEXT);

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!((disk.read(A), disk.read(B)), (None, None));
    assert_eq!(all_nodes(&workspace, A), Err(no_such_file(A)));
    assert_unsaved(&workspace, &[(B, false)]);
    save(&workspace);
    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
}

#[test]
fn a_file_not_open_is_not_opened() {
    let (workspace, disk) = workspace_with(A, A_TEXT);

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B)]));

    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
    disk.write(B, OTHER_TEXT);
    let node = all_nodes(&workspace, B).unwrap()[0].id;
    assert_eq!(node.version, Text::new(OTHER_TEXT).version());
    let events = replace(&workspace, B, held(node), EDITED);
    assert_eq!(
        events,
        [Event::FileChanged {
            file: file(B),
            old: Text::new(OTHER_TEXT).version(),
            new: Text::new(EDITED).version(),
            author: Author::Person,
        }]
    );
}

#[test]
fn a_disk_change_comes_first_in_the_events() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    save(&workspace);
    disk.write(A, OTHER_TEXT);

    let events = rename(&workspace, A, B);

    assert_eq!(
        events,
        Ok(vec![
            Event::FileChanged {
                file: file(A),
                old: Text::new(EDITED).version(),
                new: Text::new(OTHER_TEXT).version(),
                author: Author::Disk,
            },
            renamed(A, B),
        ])
    );
    assert_eq!(text_now(&workspace, B), OTHER_TEXT);
    assert_unsaved(&workspace, &[]);
}

#[test]
fn something_at_the_new_path_is_refused() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.write(B, OTHER_TEXT);
    disk.write_bytes("src/bytes", &[0xff, 0xfe]);
    create(&workspace, "src/new.rs", OTHER_TEXT);

    for taken in [B, "src/bytes", "src/new.rs", A] {
        assert_eq!(rename(&workspace, A, taken), Err(already_there(taken)));
    }

    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
    assert_eq!(disk.read(B).as_deref(), Some(OTHER_TEXT));
    assert_eq!(disk.read("src/new.rs"), None);
    assert_eq!(text_now(&workspace, A), EDITED);
    assert_eq!(text_now(&workspace, "src/new.rs"), OTHER_TEXT);
    assert_unsaved(&workspace, &[(A, false), ("src/new.rs", false)]);
}

#[test]
fn a_file_that_appears_meanwhile_is_not_replaced() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.appears_at_next_new_file(B, OTHER_TEXT);

    assert_eq!(rename(&workspace, A, B), Err(already_there(B)));

    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
    assert_eq!(disk.read(B).as_deref(), Some(OTHER_TEXT));
    assert_unsaved(&workspace, &[(A, false)]);
}

#[test]
fn a_path_beneath_a_file_is_refused() {
    let (workspace, disk) = workspace_with(A, A_TEXT);

    assert_eq!(
        rename(&workspace, A, "src/a.rs/b.rs"),
        Err(Refusal::Disk {
            file: file("src/a.rs/b.rs"),
            message: "src/a.rs is not a folder".to_string(),
        })
    );
    assert_eq!(disk.read(A).as_deref(), Some(A_TEXT));
}

#[test]
fn a_disk_that_moved_is_for_the_person() {
    let changed_on_disk = Refusal::ChangedOnDisk { file: file(A) };

    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.write(A, OTHER_TEXT);
    assert_eq!(rename(&workspace, A, B), Err(changed_on_disk.clone()));
    assert_eq!(disk.read(A).as_deref(), Some(OTHER_TEXT));
    assert_eq!(disk.read(B), None);
    assert_unsaved(&workspace, &[(A, true)]);

    let (workspace, disk) = workspace_with_an_unsaved_edit();
    disk.delete(A);
    assert_eq!(rename(&workspace, A, B), Err(changed_on_disk));
    assert_eq!(disk.read(B), None);
    assert_unsaved(&workspace, &[(A, true)]);
    assert_eq!(text_now(&workspace, A), EDITED);
}

#[test]
fn no_such_file_and_not_utf8() {
    let (workspace, disk) = Workspace::in_memory();
    assert_eq!(rename(&workspace, A, B), Err(no_such_file(A)));

    disk.write_bytes(A, &[0xff, 0xfe]);
    assert_eq!(
        rename(&workspace, A, B),
        Err(Refusal::NotUtf8 { file: file(A) })
    );
    assert_eq!(disk.read(B), None);
}

#[test]
fn a_name_of_another_language_is_parsed_again() {
    let (workspace, _disk) = workspace_with("notes.txt", "not rust");
    rename(&workspace, "notes.txt", "notes.rs").unwrap();
    assert_eq!(all_nodes(&workspace, "notes.rs").unwrap().len(), 1);

    let (workspace, disk) = workspace_with("a.txt", "a note\n");
    let before_the_edit = whole(&workspace, "a.txt");
    replace_whole(&workspace, "a.txt", A_TEXT);
    let after_the_edit = whole(&workspace, "a.txt");
    // Before the rename the version is known, and the id is refused only as a guess.
    assert_eq!(
        read(&workspace, "a.txt", before_the_edit.clone()),
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );

    rename(&workspace, "a.txt", "a.rs").unwrap();

    let kinds: Vec<String> = all_nodes(&workspace, "a.rs")
        .unwrap()
        .into_iter()
        .map(|line| line.kind)
        .collect();
    assert!(kinds.contains(&"function_item".to_string()), "{kinds:?}");
    assert_eq!(disk.read("a.rs").as_deref(), Some("a note\n"));
    assert_unsaved(&workspace, &[("a.rs", false)]);
    assert_eq!(
        read(&workspace, "a.rs", before_the_edit),
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
    // The hash of the file's own node covers the nodes now found in it, so it is another hash.
    assert_eq!(
        read(&workspace, "a.rs", after_the_edit),
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
    assert_eq!(text_now(&workspace, "a.rs"), A_TEXT);
}

/// A text that both Markdown and YAML read: two paragraphs, or two pairs.
const TWO_GRAMMARS: &str = "a: 1\n\nb: 2\n";

/// The ids of every node of `path` as it is now, as an author holds them.
fn all_held(workspace: &Workspace, path: &str) -> Vec<HeldNode> {
    let all = all_nodes(workspace, path).unwrap();
    all.into_iter().map(|node| held(node.id)).collect()
}

/// The id of the last node of `kind`, as an author holds it.
fn last_of_kind(workspace: &Workspace, path: &str, kind: &str) -> HeldNode {
    let all = all_nodes(workspace, path).unwrap();
    held(all.iter().rfind(|node| node.kind == kind).unwrap().id)
}

/// What each command that takes an id answers for `node`: read, insert, replace and delete, in that
/// order, each `None` when it goes through.
fn refusals(workspace: &Workspace, path: &str, node: &HeldNode) -> [Option<Refusal>; 4] {
    let insert = InsertNodeRequest {
        file: file(path),
        beside: Beside::After(node.clone()),
        text: "c: 3".to_string(),
        author: Author::Person,
    };
    let replace = ReplaceNodeRequest {
        file: file(path),
        node: node.clone(),
        text: "d: 4".to_string(),
        author: Author::Person,
    };
    let delete = DeleteNodeRequest {
        file: file(path),
        node: node.clone(),
        author: Author::Person,
    };
    [
        read(workspace, path, node.clone()).err(),
        insert_node(workspace, &insert).err(),
        replace_node(workspace, &replace).err(),
        delete_node(workspace, &delete).err(),
    ]
}

fn assert_all_refused(workspace: &Workspace, path: &str, nodes: &[HeldNode]) {
    let read_again = || Some(Refusal::ReadAgain(ReadAgain::VersionNotKept));
    for node in nodes {
        assert_eq!(
            refusals(workspace, path, node),
            [(); 4].map(|()| read_again()),
            "{node:?}"
        );
    }
}

/// The file on the disk that nobody opened, and the same file open.
fn not_open_and_open(path: &str, text: &str) -> [(Workspace, TestDisk); 2] {
    let not_open = workspace_with(path, text);
    let open = Workspace::in_memory();
    create(&open.0, path, text);
    [not_open, open]
}

#[test]
fn an_id_read_under_another_grammar_is_refused() {
    for (workspace, _disk) in not_open_and_open("a.md", TWO_GRAMMARS) {
        let read_as_markdown = all_held(&workspace, "a.md");
        assert_eq!(read_as_markdown.len(), 5);

        rename(&workspace, "a.md", "a.yaml").unwrap();

        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
        assert_eq!(text_now(&workspace, "a.yaml"), TWO_GRAMMARS);

        let pair = last_of_kind(&workspace, "a.yaml", "block_mapping_pair");
        replace(&workspace, "a.yaml", pair, "b: 3");

        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
        assert_eq!(text_now(&workspace, "a.yaml"), "a: 1\n\nb: 3\n");
    }
}

/// The step from a broken text to the next has no map, so the steps start again there.
#[test]
fn an_id_read_under_another_grammar_is_refused_after_a_broken_text_too() {
    let (workspace, disk) = workspace_with("a.md", TWO_GRAMMARS);
    let read_as_markdown = all_held(&workspace, "a.md");
    rename(&workspace, "a.md", "a.yaml").unwrap();
    let read_as_yaml = all_held(&workspace, "a.yaml");
    for text in ["a: [1\n", TWO_GRAMMARS] {
        disk.write("a.yaml", text);
        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
    }

    for node in read_as_yaml {
        assert!(read(&workspace, "a.yaml", node).is_ok());
    }
}

#[test]
fn an_id_read_after_a_rename_to_another_grammar_is_good() {
    let the_four = |workspace: &Workspace, node: &HeldNode| {
        let refused = refusals(workspace, "a.yaml", node);
        // The replace changed the node, so the delete of it by the same id is another matter.
        assert_eq!(refused[..3], [None, None, None], "{node:?}");
    };
    for (workspace, _disk) in not_open_and_open("a.md", TWO_GRAMMARS) {
        rename(&workspace, "a.md", "a.yaml").unwrap();
        let first = held(all_nodes(&workspace, "a.yaml").unwrap()[4].id);
        let last = last_of_kind(&workspace, "a.yaml", "block_mapping_pair");

        the_four(&workspace, &last);
        assert_eq!(text_now(&workspace, "a.yaml"), "a: 1\n\nd: 4\n\nc: 3\n");
        delete(&workspace, "a.yaml", first);
        assert_eq!(text_now(&workspace, "a.yaml"), "d: 4\n\nc: 3\n");
    }
}

/// The discard brings back the text of the version the id was read in, now with other nodes.
#[test]
fn an_id_read_under_another_grammar_is_refused_when_its_text_comes_back() {
    let (workspace, _disk) = workspace_with("a.md", TWO_GRAMMARS);
    let read_as_markdown = all_held(&workspace, "a.md");
    replace_whole(&workspace, "a.md", "a: 1\n\nb: 9\n");
    rename(&workspace, "a.md", "a.yaml").unwrap();
    discard(&workspace, "a.yaml");
    assert_eq!(text_now(&workspace, "a.yaml"), TWO_GRAMMARS);

    assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
}

/// The second rename keeps the steps, as an empty text has the same one node under both names; the
/// text then comes back to a version the first rename read as YAML.
#[test]
fn a_fresh_id_is_good_after_two_renames() {
    let (workspace, _disk) = workspace_with("a.md", "a: 1\n");
    rename(&workspace, "a.md", "a.yaml").unwrap();
    let pair = last_of_kind(&workspace, "a.yaml", "block_mapping_pair");
    delete(&workspace, "a.yaml", pair);
    rename(&workspace, "a.yaml", "a.txt").unwrap();
    replace_whole(&workspace, "a.txt", "a: 1\n");

    let fresh = whole(&workspace, "a.txt");

    assert_eq!(
        read(&workspace, "a.txt", fresh.clone()).unwrap().text,
        "a: 1\n"
    );
    replace(&workspace, "a.txt", fresh, "b\n");
}

#[test]
fn a_name_of_the_same_grammar_keeps_every_id() {
    for (workspace, _disk) in not_open_and_open("a.yml", TWO_GRAMMARS) {
        let before = all_nodes(&workspace, "a.yml").unwrap();

        rename(&workspace, "a.yml", "a.yaml").unwrap();

        assert_eq!(all_nodes(&workspace, "a.yaml").unwrap(), before);
        for node in before {
            assert_eq!(
                read(&workspace, "a.yaml", held(node.id)).unwrap().id,
                node.id
            );
        }
    }
}

#[test]
fn a_change_of_case() {
    let (workspace, disk) = workspace_with("readme.md", "# Title\n");

    assert_eq!(
        rename(&workspace, "readme.md", "README.md"),
        Ok(vec![renamed("readme.md", "README.md")])
    );

    assert_eq!(disk.read("readme.md"), None);
    assert_eq!(disk.read("README.md").as_deref(), Some("# Title\n"));
}
