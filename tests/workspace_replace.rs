//! The version check of `workspace`: `read_node` and `replace_node` on the example of §5.4, which
//! accept a change to a node that moved but did not change, and refuse one to a node its author
//! did not see.

mod support;

use sorcerer_ide::kernel::diff::diff_within;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::{
    Author, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal, SessionNumber,
};
use support::{A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, file_changed, held};

/// A workspace whose disk holds version A at its path.
fn workspace_with_version_a() -> Workspace {
    workspace_with(A_PATH, VERSION_A)
}

fn workspace_with(path: &str, text: &str) -> Workspace {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    workspace
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn all_nodes(workspace: &Workspace, path: &str) -> Vec<NodeLine> {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request).unwrap()
}

fn nodes_of_kind(workspace: &Workspace, path: &str, kind: &str) -> Vec<NodeLine> {
    all_nodes(workspace, path)
        .into_iter()
        .filter(|line| line.kind == kind)
        .collect()
}

/// The id of the node at `position` in the file as it is now.
fn id_at(workspace: &Workspace, path: &str, position: u32) -> NodeId {
    all_nodes(workspace, path)[position as usize].id
}

fn read(workspace: &Workspace, path: &str, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node,
    };
    read_node(workspace, &request)
}

fn replace(
    workspace: &Workspace,
    path: &str,
    node: HeldNode,
    text: &str,
) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request)
}

/// The whole text of the file now, read as its node 0.
fn text_now(workspace: &Workspace, path: &str) -> String {
    let file_node = id_at(workspace, path, 0);
    read(workspace, path, held(file_node)).unwrap().text
}

/// The text of `now` in version A, bytes 990 to 1043.
fn now_in_version_a() -> String {
    VERSION_A[990..1043].to_string()
}

/// The ids of `now` (106) and `at` (88) as read in version A.
struct ReadInA {
    now: NodeId,
    at: NodeId,
}

fn read_in_a(workspace: &Workspace) -> ReadInA {
    ReadInA {
        now: id_at(workspace, A_PATH, 106),
        at: id_at(workspace, A_PATH, 88),
    }
}

/// Case 1 of §5.4 made: `at` renamed (version B), then `now` commented with its A id (version C).
fn both_replaces_made(workspace: &Workspace) -> (ReadInA, Replaced) {
    let a = read_in_a(workspace);
    replace(workspace, A_PATH, held(a.at), AT_RENAMED).unwrap();
    let commented = replace(workspace, A_PATH, held(a.now), NOW_COMMENTED).unwrap();
    (a, commented)
}

#[test]
fn the_node_moved_but_did_not_change_is_accepted() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    assert_eq!(
        read(&workspace, A_PATH, held(a.now)).unwrap().text,
        now_in_version_a()
    );

    replace(&workspace, A_PATH, held(a.at), AT_RENAMED).unwrap();

    let b = all_nodes(&workspace, A_PATH);
    let b_text = text_now(&workspace, A_PATH);
    let b_version = b[0].id.version;
    assert_eq!(b_text.len(), 1_058);
    assert_eq!(b.len(), 117);
    assert!(b_version.to_string().starts_with("ffe55842"));
    assert_eq!(b[107].kind, "function_item");
    assert_eq!(b[107].first_line, "fn now(&self) -> SystemTime {");
    assert_eq!(b_text[1002..1055], now_in_version_a());
    assert_eq!(b_text.find(&now_in_version_a()), Some(1002));

    let replaced = replace(&workspace, A_PATH, held(a.now), NOW_COMMENTED).unwrap();

    let c = all_nodes(&workspace, A_PATH);
    let c_version = c[0].id.version;
    let node = replaced.node.unwrap();
    assert_eq!(node.id.position, 107);
    assert_eq!(node.id, c[107].id);
    assert_eq!(node.text, NOW_COMMENTED);
    // §5.4 says 1,137 bytes, `6aebf20e` and `7b842a0d`, but its own sum gives 1,058 − 53 + 79
    // = 1,084, and these are the version and hash of that text.
    assert_eq!(text_now(&workspace, A_PATH).len(), 1_084);
    assert_eq!(c.len(), 118);
    assert!(
        c_version.to_string().starts_with("76b554dc"),
        "C is {c_version}"
    );
    assert!(
        node.id.hash.to_string().starts_with("89d5d34a"),
        "107 is {}",
        node.id.hash
    );
    assert_eq!(b_version, Text::new(&b_text).version());
    assert_eq!(
        c_version,
        Text::new(&text_now(&workspace, A_PATH)).version()
    );
    let change = diff_within(&Text::new(&b_text), 1002..1055, NOW_COMMENTED).unwrap();
    assert_eq!(
        replaced.events,
        [file_changed(A_PATH, &b_text, change, 2, Author::Person)]
    );
}

#[test]
fn the_node_changed_is_refused() {
    let workspace = workspace_with_version_a();
    let (a, _) = both_replaces_made(&workspace);

    let refused = replace(
        &workspace,
        A_PATH,
        held(a.now),
        "fn now(&self) -> SystemTime { x }",
    );

    let Err(Refusal::NodeChanged { now }) = refused else {
        panic!("not refused as changed: {refused:?}");
    };
    assert_eq!(now.id.position, 107);
    assert_eq!(now.text, NOW_COMMENTED);
    assert_eq!(text_now(&workspace, A_PATH).len(), 1_084);
}

#[test]
fn an_id_of_the_replaced_node_is_refused_as_changed() {
    let workspace = workspace_with_version_a();
    let (a, _) = both_replaces_made(&workspace);

    let refused = replace(&workspace, A_PATH, held(a.at), AT_RENAMED);

    let Err(Refusal::NodeChanged { now }) = refused else {
        panic!("not refused as changed: {refused:?}");
    };
    assert!(
        now.id.hash.to_string().starts_with("2c39dbb5"),
        "at is {}",
        now.id.hash
    );
}

#[test]
fn an_id_inside_the_replaced_node_must_be_read_again() {
    let workspace = workspace_with_version_a();
    let in_at = nodes_of_kind(&workspace, A_PATH, "type_identifier")
        .into_iter()
        .find(|line| line.lines == (29, 29))
        .unwrap();
    let a = read_in_a(&workspace);
    replace(&workspace, A_PATH, held(a.at), AT_RENAMED).unwrap();

    let refused = read(&workspace, A_PATH, held(in_at.id));

    assert_eq!(
        refused,
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );
}

#[test]
fn ids_outside_carry_exactly() {
    let workspace = workspace_with_version_a();
    let the_struct = id_at(&workspace, A_PATH, 75);
    both_replaces_made(&workspace);

    let read_now = read(&workspace, A_PATH, held(the_struct)).unwrap();

    assert_eq!(read_now.id.position, 75);
    assert_eq!(read_now.id.hash, the_struct.hash);
}

#[test]
fn the_reply_id_works_without_reading_again() {
    let workspace = workspace_with_version_a();
    let (_, commented) = both_replaces_made(&workspace);
    let reply_id = commented.node.unwrap().id;

    let replaced = replace(&workspace, A_PATH, held(reply_id), &now_in_version_a());

    assert_eq!(replaced.unwrap().node.unwrap().text, now_in_version_a());
}

#[test]
fn a_node_put_back_is_found_at_its_latest_place() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    let the_struct = id_at(&workspace, A_PATH, 75);
    let commented = replace(&workspace, A_PATH, held(a.now), NOW_COMMENTED).unwrap();
    let reply_id = commented.node.unwrap().id;
    replace(&workspace, A_PATH, held(reply_id), &now_in_version_a()).unwrap();
    assert_eq!(text_now(&workspace, A_PATH), VERSION_A);

    let read_now = read(&workspace, A_PATH, held(the_struct));
    // At its earliest place, A's id of `now` would be followed through both guessed replaces and
    // refused as `GuessedInsideAReplace`; at its latest there is no step after it.
    let now_read_now = read(&workspace, A_PATH, held(a.now));

    assert_eq!(read_now.unwrap().id, the_struct);
    assert_eq!(now_read_now.unwrap().id, a.now);
}

#[test]
fn a_replacement_that_breaks_the_parse_is_refused() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    let unclosed = now_in_version_a().strip_suffix('}').unwrap().to_string();

    let refused = replace(&workspace, A_PATH, held(a.now), &unclosed);

    assert_eq!(refused, Err(Refusal::BreaksTheParse));
    assert_eq!(all_nodes(&workspace, A_PATH).len(), 116);
}

#[test]
fn an_empty_replacement_is_refused() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);

    let refused = replace(&workspace, A_PATH, held(a.now), "");

    assert_eq!(refused, Err(Refusal::EmptyText));
}

#[test]
fn a_function_replaced_by_two_is_gone_but_made() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    let two = "fn earlier(&self) -> SystemTime { self.time }\n\n    fn later(&self) -> SystemTime { self.time }";

    let replaced = replace(&workspace, A_PATH, held(a.now), two).unwrap();

    assert_eq!(replaced.node, None);
    assert_eq!(nodes_of_kind(&workspace, A_PATH, "function_item").len(), 3);
    assert_eq!(
        replace(&workspace, A_PATH, held(a.now), NOW_COMMENTED),
        Err(Refusal::NodeGone)
    );
}

#[test]
fn an_unknown_version_must_be_read_again() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    let unknown = HeldNode {
        version: HexStart::parse("00000000").unwrap(),
        ..held(a.now)
    };

    let refused = replace(&workspace, A_PATH, unknown, NOW_COMMENTED);

    assert_eq!(refused, Err(Refusal::ReadAgain(ReadAgain::VersionNotKept)));
}

#[test]
fn ids_older_than_256_steps_must_be_read_again() {
    let workspace = workspace_with_version_a();
    let a = read_in_a(&workspace);
    let the_struct = id_at(&workspace, A_PATH, 75);
    let step = |number: usize| {
        format!(
            "fn now(&self) -> SystemTime {{\n        // step {number}\n        self.time\n    }}"
        )
    };
    let replace_now = |id: NodeId, number: usize| {
        let replaced = replace(&workspace, A_PATH, held(id), &step(number)).unwrap();
        replaced.node.unwrap().id
    };
    let after_256 = (1..=256).fold(a.now, replace_now);
    assert_eq!(
        read(&workspace, A_PATH, held(the_struct))
            .unwrap()
            .id
            .position,
        75
    );

    replace_now(after_256, 257);

    assert_eq!(
        read(&workspace, A_PATH, held(the_struct)),
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
}

#[test]
fn a_text_file_is_one_node_and_can_be_replaced() {
    let workspace = workspace_with("notes.txt", "# Title\n\ntext\n");
    let file_node = id_at(&workspace, "notes.txt", 0);

    let replaced = replace(&workspace, "notes.txt", held(file_node), "# New\n").unwrap();

    let lines = all_nodes(&workspace, "notes.txt");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].id.version, Text::new("# New\n").version());
    assert_eq!(lines[0].first_line, "# New");
    assert_eq!(replaced.node.unwrap().text, "# New\n");
}

#[test]
fn replace_in_a_crlf_file_keeps_the_other_bytes() {
    let workspace = workspace_with("src/c.rs", "fn a() {}\r\nfn b() {}\r\n");
    let b = nodes_of_kind(&workspace, "src/c.rs", "function_item")[1].clone();
    assert_eq!(b.lines, (2, 2));

    replace(&workspace, "src/c.rs", held(b.id), "fn b() { 1; }").unwrap();

    assert_eq!(
        text_now(&workspace, "src/c.rs"),
        "fn a() {}\r\nfn b() { 1; }\r\n"
    );
}

#[test]
fn a_broken_file_can_be_replaced_whole() {
    let workspace = workspace_with("src/b.rs", "fn x( {");
    let broken = id_at(&workspace, "src/b.rs", 0);

    replace(&workspace, "src/b.rs", held(broken), "fn x() {}\n").unwrap();

    assert_eq!(
        nodes_of_kind(&workspace, "src/b.rs", "function_item").len(),
        1
    );
    assert_eq!(
        read(&workspace, "src/b.rs", held(broken)),
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
}

#[test]
fn a_replace_carries_a_session_as_its_author() {
    let workspace = workspace_with_version_a();
    let now = id_at(&workspace, A_PATH, 106);
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: held(now),
        text: NOW_COMMENTED.to_string(),
        author: Author::Session(SessionNumber::FIRST),
    };

    let replaced = replace_node(&workspace, &request).unwrap();

    let [
        Event::FileChanged {
            old, new, author, ..
        },
    ] = replaced.events.as_slice()
    else {
        panic!("not one change: {:?}", replaced.events);
    };
    assert!(old.to_string().starts_with("5613ed51"));
    assert!(new.to_string().starts_with("82d8e9cc"));
    assert_eq!(*author, Author::Session(SessionNumber::FIRST));
}
