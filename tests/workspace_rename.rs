//! `rename_file` in `workspace` (§5.8): a file gets a new path on the disk at once, never in place
//! of another file; an open file keeps its unsaved edits and the ids its author read; and the disk
//! is touched only when every refusal has been ruled out.

mod support;

use std::cell::Cell;

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use sorcerer_ide::kernel::diff::{diff, diff_within};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{
    Author, Beside, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal, short_id,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{
    AGREE_TEST, CLOCK_A, CLOCK_D, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, file_changed, held,
};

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

fn renamed(from: &str, to: &str, text: &str) -> Event {
    Event::FileRenamed {
        from: file(from),
        to: file(to),
        text: Text::new(text),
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
        Ok(vec![renamed(CLOCK_PATH, "tests/fixed_clock.rs", CLOCK_D)])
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
fn a_rename_tells_the_text_with_what_is_not_saved() {
    let (workspace, disk) = workspace_with_an_unsaved_edit();

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B, EDITED)]));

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

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B, A_TEXT)]));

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

    assert_eq!(rename(&workspace, A, B), Ok(vec![renamed(A, B, A_TEXT)]));

    assert_eq!(disk.read(A), None);
    assert_eq!(disk.read(B).as_deref(), Some(A_TEXT));
    disk.write(B, OTHER_TEXT);
    let node = all_nodes(&workspace, B).unwrap()[0].id;
    assert_eq!(node.version, Text::new(OTHER_TEXT).version());
    let events = replace(&workspace, B, held(node), EDITED);
    assert_eq!(
        events,
        [file_changed(
            B,
            OTHER_TEXT,
            diff_within(&Text::new(OTHER_TEXT), 0..OTHER_TEXT.len(), EDITED).unwrap(),
            1,
            Author::Person
        )]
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
            file_changed(
                A,
                EDITED,
                diff(&Text::new(EDITED), &Text::new(OTHER_TEXT)),
                2,
                Author::Disk
            ),
            renamed(A, B, OTHER_TEXT),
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
        Err(Refusal::ReadAgain(ReadAgain::NotANodeOfItsVersion))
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

/// Every command refuses each of `nodes`: as an id that names no node of its version, or as no node
/// at all when its position is past the end of the tree the name gives now. An id of another version
/// than the one now may also be one of a version not kept. The text stays as it was.
fn assert_all_refused(workspace: &Workspace, path: &str, nodes: &[HeldNode]) {
    let before = text_now(workspace, path);
    let nodes_now = all_nodes(workspace, path).unwrap().len();
    for node in nodes {
        let is_of_the_version_now = node.version == whole(workspace, path).version;
        let not_a_node = Refusal::ReadAgain(ReadAgain::NotANodeOfItsVersion);
        let expected = match (is_of_the_version_now, node.position as usize >= nodes_now) {
            (true, true) => vec![Refusal::NoSuchNode],
            (true, false) => vec![not_a_node],
            (false, _) => vec![not_a_node, Refusal::ReadAgain(ReadAgain::VersionNotKept)],
        };
        let refusals = refusals(workspace, path, node);
        assert!(
            refusals
                .iter()
                .flatten()
                .any(|refusal| expected.contains(refusal)),
            "{node:?}: {refusals:?}"
        );
        assert!(
            refusals.iter().all(|refusal| *refusal == refusals[0]),
            "{node:?}: {refusals:?}"
        );
    }
    assert_eq!(text_now(workspace, path), before);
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

/// The text comes back, under the third name, to a version read under the first two.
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

/// The old text comes back as a change of its own, and one more edit follows it, so the version the
/// id was read in is neither the one now nor the one the rename found.
#[test]
fn an_id_read_under_another_grammar_is_refused_after_its_text_came_back_and_was_edited() {
    let put_back: [fn(&Workspace); 2] = [
        |workspace| replace_whole(workspace, "a.yaml", TWO_GRAMMARS),
        |workspace| discard(workspace, "a.yaml"),
    ];
    for put_back in put_back {
        let (workspace, _disk) = workspace_with("a.md", TWO_GRAMMARS);
        let read_as_markdown = all_held(&workspace, "a.md");
        replace_whole(&workspace, "a.md", "a: 1\n\nb: 9\n");
        rename(&workspace, "a.md", "a.yaml").unwrap();
        put_back(&workspace);
        let read_as_yaml = last_of_kind(&workspace, "a.yaml", "block_mapping_pair");
        let first = held(all_nodes(&workspace, "a.yaml").unwrap()[4].id);
        replace(&workspace, "a.yaml", first, "a: 5");
        assert_eq!(text_now(&workspace, "a.yaml"), "a: 5\n\nb: 2\n");

        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
        let pair = read(&workspace, "a.yaml", read_as_yaml).unwrap();
        assert_eq!(pair.text, "b: 2");
    }
}

/// Moves a file with nothing unsaved on the disk, behind the core's back, as `git mv` does.
fn move_outside(disk: &TestDisk, from: &str, to: &str) {
    let text = disk.read(from).unwrap();
    disk.delete(from);
    disk.write(to, &text);
}

#[test]
fn an_id_read_before_a_move_outside_the_core_to_another_grammar_is_refused() {
    let (never_opened, disk) = workspace_with("a.md", TWO_GRAMMARS);
    let (closed, disk_of_closed) = workspace_with("a.md", "a: 1\n");
    replace_whole(&closed, "a.md", TWO_GRAMMARS);
    save(&closed);
    for (workspace, disk) in [(never_opened, disk), (closed, disk_of_closed)] {
        let read_as_markdown = all_held(&workspace, "a.md");

        move_outside(&disk, "a.md", "a.yaml");

        // The look finds the file gone, and closes it.
        assert_eq!(all_nodes(&workspace, "a.md"), Err(no_such_file("a.md")));
        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
        let pair = last_of_kind(&workspace, "a.yaml", "block_mapping_pair");
        replace(&workspace, "a.yaml", pair, "b: 3");
        assert_all_refused(&workspace, "a.yaml", &read_as_markdown);
    }
}

/// Two languages with a kind of node in common, and a text both read. At `position` both trees have
/// a node of the kind `shared`, but not of the same text, or not with the same nodes inside it.
struct SharedKind {
    paths: [&'static str; 2],
    text: &'static str,
    shared: &'static str,
    position: usize,
}

const SHARED_KINDS: [SharedKind; 2] = [
    SharedKind {
        paths: ["a.json", "a.toml"],
        text: "[\"a\"]\n",
        shared: "document",
        position: 1,
    },
    SharedKind {
        paths: ["a.json", "a.yaml"],
        text: "[\"x\", \"y\", \"z\", \"\\n\", \"\\t\", \"\\r\"]\n",
        shared: "escape_sequence",
        position: 10,
    },
];

#[test]
fn a_node_of_a_kind_two_grammars_share_is_told_apart_by_its_hash() {
    for example in SHARED_KINDS {
        for [from, to] in [example.paths, [example.paths[1], example.paths[0]]] {
            for in_the_core in [true, false] {
                let (workspace, disk) = workspace_with(from, example.text);
                let read_before = all_held(&workspace, from);
                let kind_there = |path| {
                    all_nodes(&workspace, path).unwrap()[example.position]
                        .kind
                        .clone()
                };
                assert_eq!(kind_there(from), example.shared);

                if in_the_core {
                    rename(&workspace, from, to).unwrap();
                } else {
                    move_outside(&disk, from, to);
                }

                assert_eq!(kind_there(to), example.shared);
                assert_all_refused(&workspace, to, &read_before);
                replace_whole(&workspace, to, &format!("{}\n", example.text));
                for id in &read_before {
                    assert!(read(&workspace, to, id.clone()).is_err(), "{id:?}");
                }
            }
        }
    }
}

#[test]
fn an_id_is_good_after_its_text_went_came_back_and_was_edited() {
    let (first, second) = ("fn a() {}\n\nfn b() {}\n", "fn a() {}\n\nfn c() {}\n");
    let (workspace, _disk) = workspace_with(A, first);
    let function_a = held(all_nodes(&workspace, A).unwrap()[2].id);
    replace_whole(&workspace, A, second);
    replace_whole(&workspace, A, first);
    let function_b = last_of_kind(&workspace, A, "function_item");
    replace(&workspace, A, function_b, "fn d() {}");

    let now = read(&workspace, A, function_a).unwrap();

    assert_eq!(now.text, "fn a() {}");
}

#[test]
fn an_id_whose_hash_was_never_at_its_position_is_refused() {
    let (workspace, _disk) = workspace_with(A, "fn a() {}\n\nfn b() {}\n");
    let read_first = last_of_kind(&workspace, A, "function_item");
    let wrong = HeldNode {
        hash: HexStart::parse("00000000").unwrap(),
        ..read_first.clone()
    };
    assert_all_refused(&workspace, A, std::slice::from_ref(&wrong));

    replace(&workspace, A, read_first, "fn c() {}");

    assert_all_refused(&workspace, A, &[wrong]);
}

/// The names the random test gives its file: one or two for each language, and two of none.
const NAMES: [&str; 7] = [
    "a.md", "a.yaml", "a.yml", "a.txt", "LICENSE", "a.toml", "a.json",
];

/// Whether two of `NAMES` are of one language.
fn same_language(one: &str, other: &str) -> bool {
    [["a.yaml", "a.yml"], ["a.txt", "LICENSE"]]
        .iter()
        .any(|names| names.contains(&one) && names.contains(&other))
}

/// Whole texts, most of them clean in two or more languages. The fourth has comments that are
/// twins: TOML and YAML give two different ones the same id.
const TEXTS: [&str; 6] = [
    TWO_GRAMMARS,
    "# t\n\na: 1\n",
    "- x\n- x\n- y\n",
    "[x]\n# a\n# a\n# a\n",
    "[\"x\", \"\\n\", \"\\t\", \"\\r\"]\n",
    "a = 1\n# a\nb = 1\n",
];

const PIECES: [&str; 5] = ["b: 3", "- z", "# a", "c = 2", "[y]"];

#[derive(Clone, Debug)]
enum Act {
    Edit(EditOfANode, Index, Index),
    PutBack(Index),
    Rename(Index),
    MoveOutside(Index),
    WriteOutside(Index),
    Save,
    Discard,
}

#[derive(Clone, Copy, Debug)]
enum EditOfANode {
    Replace,
    Insert,
    Delete,
}

fn any_act() -> impl Strategy<Value = Act> {
    let edit = prop_oneof![
        Just(EditOfANode::Replace),
        Just(EditOfANode::Insert),
        Just(EditOfANode::Delete),
    ];
    prop_oneof![
        3 => (edit, any::<Index>(), any::<Index>())
            .prop_map(|(edit, node, piece)| Act::Edit(edit, node, piece)),
        3 => any::<Index>().prop_map(Act::PutBack),
        3 => any::<Index>().prop_map(Act::Rename),
        1 => any::<Index>().prop_map(Act::MoveOutside),
        1 => any::<Index>().prop_map(Act::WriteOutside),
        1 => Just(Act::Save),
        2 => Just(Act::Discard),
    ]
}

/// One change of the text, as the history plays it, and as a new workspace plays it again.
#[derive(Clone, Copy)]
enum Change {
    Edit(EditOfANode, usize, &'static str),
    PutBack(&'static str),
    Discard,
}

impl Change {
    /// Makes the change in the file at `path`, and says whether it was made.
    fn made_in(self, workspace: &Workspace, path: &str) -> bool {
        let node = |position: usize| all_held(workspace, path)[position].clone();
        let (file, author) = (file(path), Author::Person);
        let replace = |node, text: &str| ReplaceNodeRequest {
            file: file.clone(),
            node,
            text: text.to_string(),
            author,
        };
        match self {
            Change::Edit(EditOfANode::Replace, position, text) => {
                replace_node(workspace, &replace(node(position), text)).is_ok()
            }
            Change::Edit(EditOfANode::Insert, position, text) => {
                let request = InsertNodeRequest {
                    file,
                    beside: Beside::After(node(position)),
                    text: text.to_string(),
                    author,
                };
                insert_node(workspace, &request).is_ok()
            }
            Change::Edit(EditOfANode::Delete, position, _) => {
                let node = node(position);
                delete_node(workspace, &DeleteNodeRequest { file, node, author }).is_ok()
            }
            Change::PutBack(text) => replace_node(workspace, &replace(node(0), text)).is_ok(),
            Change::Discard => {
                let request = DiscardEditsRequest { file, author };
                !discard_edits(workspace, &request).unwrap().is_empty()
            }
        }
    }
}

/// One moment of the history of a file.
struct Moment {
    nodes: Vec<NodeLine>,
    texts: Vec<String>,
    /// Where each node is in the next moment, when it can be followed there for certain. Empty in
    /// the last moment.
    next: Vec<Option<usize>>,
}

/// A file with every moment it went through. What an id may name is worked out from the moments
/// alone, each step on its own in a new workspace, which knows no other name and no older version.
struct History {
    workspace: Workspace,
    disk: TestDisk,
    path: &'static str,
    moments: Vec<Moment>,
}

/// What the ids read in a history did at one moment.
#[derive(Clone, Copy, Default)]
struct Tally {
    answered: usize,
    refused: usize,
    /// Answered with a twin: a node on other lines than the one read, under another name.
    twins: usize,
}

impl History {
    fn starting_with(path: &'static str, text: &str) -> History {
        let (workspace, disk) = workspace_with(path, text);
        let mut history = History {
            workspace,
            disk,
            path,
            moments: Vec::new(),
        };
        history.goes_on(Vec::new());
        history
    }

    fn now(&self) -> &Moment {
        self.moments.last().unwrap()
    }

    /// Adds the moment now, reached from the last one with each node going where `next` says.
    fn goes_on(&mut self, next: Vec<Option<usize>>) {
        let nodes = all_nodes(&self.workspace, self.path).unwrap();
        let text_of = |node: &NodeLine| {
            let node = held(node.id);
            read(&self.workspace, self.path, node).unwrap().text
        };
        let texts = nodes.iter().map(text_of).collect();
        if let Some(last) = self.moments.last_mut() {
            last.next = next;
        }
        self.moments.push(Moment {
            nodes,
            texts,
            next: Vec::new(),
        });
    }

    /// Plays `act`. One the core refuses changes nothing. A discard that starts from an empty text
    /// is left out, as `played_alone` cannot open a file with one.
    fn act(&mut self, act: &Act) {
        let empty = self.now().texts[0].is_empty();
        match act {
            Act::Discard | Act::MoveOutside(_) | Act::WriteOutside(_) if empty => {}
            Act::Edit(edit, node, piece) => {
                let position = node.index(self.now().nodes.len());
                self.change(Change::Edit(*edit, position, piece.get(&PIECES)));
            }
            Act::PutBack(text) => self.change(Change::PutBack(text.get(&TEXTS))),
            Act::Discard => self.change(Change::Discard),
            Act::Rename(name) => self.rename(name.get(&NAMES)),
            Act::MoveOutside(name) => self.move_outside(name.get(&NAMES)),
            Act::WriteOutside(text) => self.write_outside(text.get(&TEXTS)),
            Act::Save => {
                save(&self.workspace);
            }
        }
    }

    fn change(&mut self, change: Change) {
        let made = change.made_in(&self.workspace, self.path);
        let next = self.played_alone(change, made);
        if made {
            self.goes_on(next);
        }
    }

    /// Makes `change` in a new workspace that holds the text now open, and says where each node is
    /// after it.
    fn played_alone(&self, change: Change, made: bool) -> Vec<Option<usize>> {
        let text = &self.now().texts[0];
        let (alone, disk) = workspace_with(self.path, text);
        if !text.is_empty() {
            replace_whole(&alone, self.path, text);
        }
        let before = all_held(&alone, self.path);
        if let Change::Discard = change {
            disk.write(self.path, &self.disk.read(self.path).unwrap());
        }
        assert_eq!(change.made_in(&alone, self.path), made);
        let place = |node| Some(read(&alone, self.path, node).ok()?.id.position as usize);
        before.into_iter().map(place).collect()
    }

    /// A rename to a name of the same language keeps every node where it is; one to another
    /// language leads from none of the old nodes to a new one.
    fn rename(&mut self, to: &'static str) {
        if to == self.path {
            return;
        }
        rename(&self.workspace, self.path, to).unwrap();
        let same = same_language(self.path, to);
        self.path = to;
        let count = self.now().nodes.len();
        self.goes_on((0..count).map(|node| same.then_some(node)).collect());
    }

    /// A move outside the core closes the file, and with it goes all that was known of it.
    fn move_outside(&mut self, to: &'static str) {
        if to == self.path {
            return;
        }
        self.change(Change::Discard);
        move_outside(&self.disk, self.path, to);
        assert!(all_nodes(&self.workspace, self.path).is_err());
        self.path = to;
        self.goes_on(vec![None; self.now().nodes.len()]);
    }

    /// Another program writes the file while it is open with nothing unsaved, and the core takes the
    /// change in.
    fn write_outside(&mut self, text: &str) {
        self.change(Change::Discard);
        let now = self.now().texts[0].clone();
        if now.is_empty() {
            return;
        }
        let (alone, disk) = workspace_with(self.path, &now);
        let next = places_after_a_write_outside(&alone, &disk, self.path, text);
        places_after_a_write_outside(&self.workspace, &self.disk, self.path, text);
        assert_eq!(text_now(&self.workspace, self.path), text);
        self.goes_on(next);
    }

    /// The last moment that had a node with this very id, and where that node is now.
    fn followed(&self, id: NodeId) -> Option<(&Moment, usize)> {
        let position = id.position as usize;
        let had_it = |moment: &Moment| moment.nodes.get(position).map(|node| node.id) == Some(id);
        let last = self.moments.iter().rposition(had_it).unwrap();
        let now = self.moments[last..self.moments.len() - 1]
            .iter()
            .try_fold(position, |position, moment| moment.next[position])?;
        Some((&self.moments[last], now))
    }

    /// Reads the file now by every id ever read. Each answers with the node followed from the last
    /// moment that had that id, or is refused when that node cannot be followed.
    fn check_every_id(&self) -> Tally {
        let mut tally = Tally::default();
        for moment in &self.moments {
            for (node, text) in moment.nodes.iter().zip(&moment.texts) {
                let answer = read(&self.workspace, self.path, held(node.id));
                let expected = self.followed(node.id);
                assert_eq!(
                    answer.as_ref().ok().map(|now| now.id.position as usize),
                    expected.map(|(_, now)| now),
                    "{node:?} in {}: {answer:?}",
                    self.path
                );
                let Some((followed_from, _)) = expected else {
                    tally.refused += 1;
                    continue;
                };
                let position = node.id.position as usize;
                let named = &followed_from.nodes[position];
                assert_eq!(
                    (&named.kind, &followed_from.texts[position]),
                    (&node.kind, text)
                );
                tally.answered += 1;
                tally.twins += usize::from(named.lines != node.lines);
            }
        }
        tally
    }
}

/// Opens the file at `path`, writes `text` over it on the disk, and has a command take that in: a
/// query would not keep it. Where each node is then, when it can be followed for certain.
fn places_after_a_write_outside(
    workspace: &Workspace,
    disk: &TestDisk,
    path: &str,
    text: &str,
) -> Vec<Option<usize>> {
    replace_whole(workspace, path, &text_now(workspace, path));
    let before = all_held(workspace, path);
    disk.write(path, text);
    let refused = InsertNodeRequest {
        file: file(path),
        beside: Beside::After(before[0].clone()),
        text: String::new(),
        author: Author::Person,
    };
    assert!(insert_node(workspace, &refused).is_err());
    let place = |node| Some(read(workspace, path, node).ok()?.id.position as usize);
    before.into_iter().map(place).collect()
}

/// The same cases on every run, and no file of failing ones.
fn config() -> Config {
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(20_261_225),
        failure_persistence: None,
        ..Config::default()
    }
}

/// Every id ever read is refused, or names a node followed from one with that very id: the same
/// position, version and hash, so the same kind and text. The one thing left open is a twin.
#[test]
fn an_id_never_names_a_node_its_hash_does_not_lead_to() {
    let total = Cell::new(Tally::default());
    let cases = (
        any::<Index>(),
        any::<Index>(),
        proptest::collection::vec(any_act(), 1..12),
    );

    let outcome = TestRunner::new(config()).run(&cases, |(name, text, acts)| {
        let mut history = History::starting_with(name.get(&NAMES), text.get(&TEXTS));
        for act in &acts {
            history.act(act);
            let (tally, so_far) = (history.check_every_id(), total.get());
            total.set(Tally {
                answered: so_far.answered + tally.answered,
                refused: so_far.refused + tally.refused,
                twins: so_far.twins + tally.twins,
            });
        }
        Ok(())
    });

    outcome.unwrap();
    let Tally {
        answered,
        refused,
        twins,
    } = total.get();
    assert!(
        answered > 5_000 && refused > 10_000 && twins > 0,
        "{answered} answered, {refused} refused, {twins} twins"
    );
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

/// `[` is one node as text, and as JSON that does not parse. The rename to another language still
/// forgets the steps before it: the file starts again, as if it had just been opened.
#[test]
fn a_name_of_another_language_starts_again_even_with_equal_nodes() {
    let history = |to: &str| {
        let (workspace, _disk) = workspace_with("a.txt", "one\n");
        let first = whole(&workspace, "a.txt");
        replace_whole(&workspace, "a.txt", "[");
        rename(&workspace, "a.txt", to).unwrap();
        assert_eq!(all_nodes(&workspace, to).unwrap().len(), 1);
        assert_unsaved(&workspace, &[(to, false)]);
        assert_eq!(text_now(&workspace, to), "[");
        read(&workspace, to, first)
    };

    let kept = history("LICENSE");
    let started_again = history("a.json");

    // The version before is known, and the id is refused only as a guess.
    assert_eq!(
        kept,
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );
    assert_eq!(
        started_again,
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
}

#[test]
fn a_refused_rename_to_another_language_leaves_the_edits_and_the_ids() {
    let (workspace, disk) = workspace_with("a.md", "# Old\n");
    disk.write("taken.yaml", "a: 1\n");
    replace_whole(&workspace, "a.md", TWO_GRAMMARS);
    let ids = all_held(&workspace, "a.md");

    for to in ["taken.yaml", "taken.yaml/a.yaml"] {
        rename(&workspace, "a.md", to).unwrap_err();
    }

    assert_eq!(text_now(&workspace, "a.md"), TWO_GRAMMARS);
    assert_eq!(all_held(&workspace, "a.md"), ids);
    assert_unsaved(&workspace, &[("a.md", false)]);
    assert_eq!(disk.read("a.md").as_deref(), Some("# Old\n"));
}

#[test]
fn unsaved_edits_are_saved_under_a_name_of_another_language() {
    let (workspace, disk) = workspace_with("a.md", "# Old\n");
    replace_whole(&workspace, "a.md", TWO_GRAMMARS);

    rename(&workspace, "a.md", "a.yaml").unwrap();
    assert_eq!(disk.read("a.yaml").as_deref(), Some("# Old\n"));
    save(&workspace);

    assert_eq!(disk.read("a.yaml").as_deref(), Some(TWO_GRAMMARS));
}

#[test]
fn a_file_not_open_is_not_opened_by_a_name_of_another_language() {
    let (workspace, disk) = workspace_with("a.md", TWO_GRAMMARS);
    rename(&workspace, "a.md", "a.yaml").unwrap();

    // Were the file open, the disk's change would come first in the events.
    disk.write("a.yaml", "c: 3\n");
    let events = replace(&workspace, "a.yaml", whole(&workspace, "a.yaml"), "d: 4\n");

    assert_eq!(events.len(), 1, "{events:?}");
}

/// The limit that is left: two comments of one text, in TOML and in YAML, with the same position
/// and hash. No part of the id differs, so the id of one names the other.
#[test]
fn a_twin_in_another_language_has_the_same_id() {
    let (workspace, _disk) = workspace_with("a.toml", "[x]\n# a\n# a\n# a\n");
    let in_toml = all_nodes(&workspace, "a.toml").unwrap()[5].clone();
    assert_eq!(short_id(&in_toml.id), "5@1b3636f4.b936396c");
    assert_eq!(in_toml.lines, (3, 3));

    rename(&workspace, "a.toml", "a.yaml").unwrap();

    let in_yaml = read(&workspace, "a.yaml", held(in_toml.id)).unwrap();
    assert_eq!((in_yaml.id, in_yaml.lines), (in_toml.id, (2, 2)));
}

#[test]
fn a_change_of_case() {
    let (workspace, disk) = workspace_with("readme.md", "# Title\n");

    assert_eq!(
        rename(&workspace, "readme.md", "README.md"),
        Ok(vec![renamed("readme.md", "README.md", "# Title\n")])
    );
    assert_eq!(disk.read("readme.md"), None);
    assert_eq!(disk.read("README.md").as_deref(), Some("# Title\n"));
}
