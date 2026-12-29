//! The `file_text` and `whole_lines` queries of `workspace`: a file's text with its version, and the
//! whole lines of a node, as the window needs them. Read from the in-memory disk.

mod support;

use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use sorcerer_ide::workspace::{Author, Event, FilePath, HeldNode, LastChange, Refusal, WholeLines};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, AT_RENAMED, CLOCK_A, CLOCK_PATH, NOW_COMMENTED, VERSION_A, VERSION_D, held};

const AT: u32 = 88;
const NOW: u32 = 106;
const THIRD_TEST_OF_THE_CLOCK: u32 = 188;

fn workspace_with(path: &str, text: &str) -> Workspace {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    workspace
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The id of the node at `position`, as an author holds it after reading it.
fn held_at(workspace: &Workspace, path: &str, position: u32) -> HeldNode {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    let lines = nodes(workspace, &request).unwrap();
    let line = lines.iter().find(|line| line.id.position == position);
    held(line.unwrap().id)
}

fn lines_of(workspace: &Workspace, path: &str, node: HeldNode) -> Result<WholeLines, Refusal> {
    let request = WholeLinesRequest {
        file: file(path),
        node,
    };
    whole_lines(workspace, &request)
}

fn replace(workspace: &Workspace, path: &str, node: HeldNode, text: &str) {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap();
}

#[test]
fn the_text_of_version_a_with_its_version() {
    let workspace = workspace_with(A_PATH, VERSION_A);

    let text = file_text(&workspace, &file(A_PATH)).unwrap();

    assert_eq!(text.text, VERSION_A);
    assert!(text.version.to_string().starts_with("5613ed51"));
    assert!(!text.unsaved);
}

#[test]
fn a_file_with_a_change_not_saved_is_unsaved() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let at = held_at(&workspace, A_PATH, AT);
    replace(&workspace, A_PATH, at, AT_RENAMED);

    let text = file_text(&workspace, &file(A_PATH)).unwrap();

    assert!(text.unsaved);
    assert!(text.text.contains("instant: SystemTime"));
}

#[test]
fn a_file_that_is_not_there_has_no_text() {
    let workspace = workspace_with(A_PATH, VERSION_A);

    let refused = file_text(&workspace, &file("src/nothing.rs"));

    assert_eq!(
        refused.unwrap_err(),
        Refusal::NoSuchFile {
            file: file("src/nothing.rs")
        }
    );
}

#[test]
fn the_whole_lines_of_now() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let now = held_at(&workspace, A_PATH, NOW);

    let now = lines_of(&workspace, A_PATH, now).unwrap();

    assert_eq!(now.bytes, 986..1044);
    assert_eq!(now.lines, (35, 37));
    assert_eq!(now.mark.kind, "function_item");
    assert_eq!(now.mark.first_line, "fn now(&self) -> SystemTime {");
    assert!(now.mark.hash.to_string().starts_with("76887934"));
    assert!(!now.whole_file);
    assert!(now.version.to_string().starts_with("5613ed51"));
}

#[test]
fn the_file_and_the_grammars_root_below_it_are_the_whole_file() {
    let workspace = workspace_with(A_PATH, VERSION_A);

    let [whole, root] = [0, 1].map(|position| {
        let node = held_at(&workspace, A_PATH, position);
        lines_of(&workspace, A_PATH, node).unwrap()
    });

    assert_eq!(whole.bytes, 0..1046);
    assert_eq!(whole.lines, (1, 38));
    assert_eq!(whole.mark.kind, "file");
    assert!(whole.whole_file);
    assert_eq!(root, whole);
}

#[test]
fn a_node_with_an_attribute_above_it_starts_at_the_attributes_line() {
    let workspace = workspace_with(CLOCK_PATH, CLOCK_A);
    let third_test = held_at(&workspace, CLOCK_PATH, THIRD_TEST_OF_THE_CLOCK);

    let whole = lines_of(&workspace, CLOCK_PATH, third_test).unwrap();

    assert_eq!(whole.lines, (37, 42));
    assert!(!whole.whole_file);
}

#[test]
fn a_node_that_shares_its_line_is_refused() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let request = NodesRequest {
        file: file(A_PATH),
        kind: Some("identifier".to_string()),
        lines: Some((35, 35)),
    };
    let name_of_now = nodes(&workspace, &request).unwrap().remove(0);
    let now = held_at(&workspace, A_PATH, NOW);

    let refused = lines_of(&workspace, A_PATH, held(name_of_now.id));

    let Err(Refusal::SharesALine { around }) = refused else {
        panic!("expected SharesALine, got {refused:?}");
    };
    assert_eq!(around.position, now.position);
}

#[test]
fn a_node_that_changed_since_it_was_read_is_refused() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let now = held_at(&workspace, A_PATH, NOW);
    replace(&workspace, A_PATH, now.clone(), NOW_COMMENTED);

    let refused = lines_of(&workspace, A_PATH, now);

    assert!(matches!(refused, Err(Refusal::NodeChanged { .. })));
}

#[test]
fn a_file_that_is_not_there_has_no_lines() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let node = held_at(&workspace, A_PATH, NOW);

    let refused = lines_of(&workspace, "src/nothing.rs", node);

    assert!(matches!(refused, Err(Refusal::NoSuchFile { .. })));
}

#[test]
fn an_empty_file_is_one_empty_line() {
    let workspace = workspace_with("src/empty.rs", "");
    let node = held_at(&workspace, "src/empty.rs", 0);

    let whole = lines_of(&workspace, "src/empty.rs", node).unwrap();

    assert_eq!(whole.bytes, 0..0);
    assert_eq!(whole.lines, (1, 1));
    assert!(whole.whole_file);
}

#[test]
fn a_file_with_no_last_line_end_goes_to_its_length() {
    let workspace = workspace_with("src/short.rs", "fn a() {}");
    let node = held_at(&workspace, "src/short.rs", 0);

    let whole = lines_of(&workspace, "src/short.rs", node).unwrap();

    assert_eq!(whole.bytes, 0..9);
    assert_eq!(whole.lines, (1, 1));
}

#[test]
fn lines_opened_are_the_querys_with_the_text_they_are_measured_in() {
    let workspace = workspace_with(A_PATH, VERSION_A);
    let node = held_at(&workspace, A_PATH, NOW);
    let request = WholeLinesRequest {
        file: file(A_PATH),
        node: node.clone(),
    };

    let opened = open_lines(&workspace, &request).unwrap();

    assert_eq!(opened.lines, lines_of(&workspace, A_PATH, node).unwrap());
    assert_eq!(opened.lines.last_change, LastChange::NoneYet);
    assert_eq!(opened.text, file_text(&workspace, &file(A_PATH)).unwrap());
    assert!(!opened.text.unsaved);
}

#[test]
fn a_file_whose_lines_were_opened_stays_open() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let request = WholeLinesRequest {
        file: file(A_PATH),
        node: held_at(&workspace, A_PATH, NOW),
    };
    let opened = open_lines(&workspace, &request).unwrap();
    let on_opening = announced.take();

    disk.write(A_PATH, &VERSION_D);
    let read_again = open_lines(&workspace, &request);

    assert_eq!(on_opening, []);
    assert!(matches!(read_again, Err(Refusal::ReadAgain(_))));
    let events = announced.take();
    let [
        Event::FileChanged {
            old, author, text, ..
        },
    ] = &events[..]
    else {
        panic!("expected one FileChanged, got {events:?}");
    };
    assert_eq!(*old, opened.lines.version);
    assert_eq!(*author, Author::Disk);
    assert_eq!(text.to_string(), *VERSION_D);
}

#[test]
fn lines_that_are_refused_open_nothing() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let read_in_a = held_at(&workspace, A_PATH, NOW);
    disk.write(A_PATH, &VERSION_D);
    let request = |node| WholeLinesRequest {
        file: file(A_PATH),
        node,
    };

    let refused = open_lines(&workspace, &request(read_in_a));
    disk.write(A_PATH, VERSION_A);
    let opened = open_lines(&workspace, &request(held_at(&workspace, A_PATH, NOW)));

    assert!(refused.is_err());
    assert!(opened.is_ok());
    assert_eq!(announced.take(), []);
}
