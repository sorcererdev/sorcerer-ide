//! `settle` (§5.2 of the window design), and what a file's nodes are while typed edits are not
//! settled: the commands settle first, the queries work on a copy, and a text that does not parse
//! is one node (see `workspace_broken.rs`).

mod support;

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{Announced, ParsesCounted, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use sorcerer_ide::workspace::{
    Author, Beside, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal,
    SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, VERSION_D, held};

/// Nodes of version A, by their position.
const AT: u32 = 88;
const NOW: u32 = 106;

/// The end of `self.time` in version A, where the design's example types.
const AFTER_SELF_TIME: usize = 1037;

/// A Rust file that does not parse when it is opened, and its text.
const BROKEN_PATH: &str = "src/broken.rs";
const BROKEN: &str = "fn (";

const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// A workspace whose disk holds version A at its path, and that disk.
fn over_version_a() -> (Workspace, TestDisk) {
    over(A_PATH, VERSION_A)
}

fn over(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The person puts `text` in place of `range` of the file as it is now.
fn type_in(workspace: &Workspace, path: &str, range: Range<usize>, text: &str) {
    type_as(workspace, path, range, text, Author::Person);
}

fn type_as(workspace: &Workspace, path: &str, range: Range<usize>, text: &str, author: Author) {
    let now = file_text(workspace, &file(path)).unwrap();
    let edit = TextEdit {
        file: file(path),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        range,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let edits = vec![edit];
    edit_text(workspace, &EditTextRequest { edits, author }).unwrap();
}

/// Types `(` after `self.time`: version A becomes version B, which does not parse.
fn type_the_opening_bracket(workspace: &Workspace) {
    type_in(workspace, A_PATH, AFTER_SELF_TIME..AFTER_SELF_TIME, "(");
}

/// Types `(` and `)` after `self.time`: version A becomes version C, by way of B.
fn type_both_brackets(workspace: &Workspace) {
    type_the_opening_bracket(workspace);
    let after_the_first = AFTER_SELF_TIME + 1;
    type_in(workspace, A_PATH, after_the_first..after_the_first, ")");
}

fn settle_a(workspace: &Workspace) -> Settled {
    settle(workspace, &file(A_PATH)).unwrap()
}

fn list(workspace: &Workspace, path: &str) -> Result<Vec<NodeLine>, Refusal> {
    let every_node = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &every_node)
}

fn node_count(workspace: &Workspace, path: &str) -> usize {
    list(workspace, path).unwrap().len()
}

/// The id of the node at `position` of the file at `path` now, as an author holds it.
fn id_at(workspace: &Workspace, path: &str, position: u32) -> HeldNode {
    held(list(workspace, path).unwrap()[position as usize].id)
}

fn read(workspace: &Workspace, path: &str, node: &HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node: node.clone(),
    };
    read_node(workspace, &request)
}

/// The agent replaces a node of the example file.
fn replace(workspace: &Workspace, node: &HeldNode, text: &str) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: node.clone(),
        text: text.to_string(),
        author: AGENT,
    };
    replace_node(workspace, &request)
}

fn save(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

fn rename(workspace: &Workspace, to: &str) {
    let request = RenameFileRequest {
        file: file(A_PATH),
        to: file(to),
        author: Author::Person,
    };
    rename_file(workspace, &request).unwrap();
}

fn not_parsing(path: &str, author: Author) -> Refusal {
    Refusal::NotParsing {
        file: file(path),
        author: Some(author),
    }
}

fn read_again(why: ReadAgain) -> Refusal {
    Refusal::ReadAgain(why)
}

/// The node a replace was refused for, as it is now.
fn changed_node(refused: Result<Replaced, Refusal>) -> NodeNow {
    match refused {
        Err(Refusal::NodeChanged { now }) => now,
        other => panic!("not refused as changed: {other:?}"),
    }
}

fn starts(id: NodeId) -> (u32, String, String) {
    let start = |digits: String| digits[..8].to_string();
    let (version, hash) = (id.version.to_string(), id.hash.to_string());
    (id.position, start(version), start(hash))
}

#[test]
fn the_example_of_the_design() {
    let (workspace, _disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    let at = id_at(&workspace, A_PATH, AT);

    type_the_opening_bracket(&workspace);
    assert_eq!(node_count(&workspace, A_PATH), 1);
    let refused = not_parsing(A_PATH, Author::Person);
    assert_eq!(replace(&workspace, &at, AT_RENAMED), Err(refused));

    let after_the_first = AFTER_SELF_TIME + 1;
    type_in(&workspace, A_PATH, after_the_first..after_the_first, ")");
    assert_eq!(settle_a(&workspace), Settled::Recorded);

    assert_eq!(node_count(&workspace, A_PATH), 118);
    let now_in_c = changed_node(replace(&workspace, &now, NOW_COMMENTED));
    let expected = (NOW, "f7dc094e".to_string(), "a425fcd3".to_string());
    assert_eq!(starts(now_in_c.id), expected);
    assert!(now_in_c.text.contains("self.time()"));
    replace(&workspace, &at, AT_RENAMED).unwrap();
}

#[test]
fn b_is_never_recorded() {
    let (workspace, _disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_the_opening_bracket(&workspace);
    let file_node_of_b = id_at(&workspace, A_PATH, 0);
    let after_the_first = AFTER_SELF_TIME + 1;
    type_in(&workspace, A_PATH, after_the_first..after_the_first, ")");
    settle_a(&workspace);

    let refused = read(&workspace, A_PATH, &file_node_of_b);
    assert_eq!(refused, Err(read_again(ReadAgain::VersionNotKept)));

    let at_in_c = read(&workspace, A_PATH, &at).unwrap();
    assert_eq!(at_in_c.id.position, AT);
    assert!(at_in_c.id.version.to_string().starts_with("f7dc094e"));
}

#[test]
fn settle_while_broken_records_nothing() {
    let (workspace, _disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_the_opening_bracket(&workspace);

    assert_eq!(settle_a(&workspace), Settled::NotParsing);
    assert_eq!(node_count(&workspace, A_PATH), 1);
    let refused = Err(not_parsing(A_PATH, Author::Person));
    assert_eq!(read(&workspace, A_PATH, &at), refused);

    let after_the_first = AFTER_SELF_TIME + 1;
    type_in(&workspace, A_PATH, after_the_first..after_the_first, ")");
    assert_eq!(settle_a(&workspace), Settled::Recorded);
    replace(&workspace, &at, AT_RENAMED).unwrap();
}

#[test]
fn settle_with_nothing_typed() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);

    // Not open.
    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    assert_eq!(parses.so_far(), 0);

    // Settled already.
    type_both_brackets(&workspace);
    assert_eq!(settle_a(&workspace), Settled::Recorded);
    let parsed = parses.so_far();
    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    assert_eq!(parses.so_far(), parsed);
}

/// Settling changes no text, so it tells of the nodes only: once, with the version they are of.
#[test]
fn settling_announces_the_new_nodes() {
    let (workspace, announced) = both_brackets_typed_and_heard();

    assert_eq!(settle_a(&workspace), Settled::Recorded);

    let events = announced.take();
    assert_eq!(events, [the_nodes_of_version_c(&workspace)]);
    assert_eq!(events[0].file_to_settle(), None);
    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    assert_eq!(announced.take(), []);
}

/// After `(` alone nothing is recorded, so there is nothing to tell.
#[test]
fn a_broken_text_announces_nothing() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    type_the_opening_bracket(&workspace);
    announced.take();

    assert_eq!(settle_a(&workspace), Settled::NotParsing);

    assert_eq!(announced.take(), []);
}

/// The replace settles the file on its way and is then refused: it tells of the nodes itself, as the
/// `settle` after it finds nothing to do.
#[test]
fn a_refused_command_that_settled_announces_the_nodes() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let now = id_at(&workspace, A_PATH, NOW);
    type_both_brackets(&workspace);
    announced.take();

    changed_node(replace(&workspace, &now, NOW_COMMENTED));

    assert_eq!(announced.take(), [the_nodes_of_version_c(&workspace)]);
    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    assert_eq!(announced.take(), []);
}

/// `open_lines` keeps the file as it settled it, and changes no text, so it tells of the nodes.
#[test]
fn opening_lines_that_settled_announces_the_nodes() {
    let (workspace, announced) = both_brackets_typed_and_heard();
    let request = WholeLinesRequest {
        file: file(A_PATH),
        node: id_at(&workspace, A_PATH, NOW),
    };

    open_lines(&workspace, &request).unwrap();

    assert_eq!(announced.take(), [the_nodes_of_version_c(&workspace)]);
}

/// The change it announces says as much, so neither the reply nor the announcements have more.
#[test]
fn a_replace_that_settled_replies_without_it() {
    let (workspace, announced) = both_brackets_typed_and_heard();
    let at_in_c = id_at(&workspace, A_PATH, AT);

    let replaced = replace(&workspace, &at_in_c, AT_RENAMED).unwrap();

    assert!(matches!(replaced.events[..], [Event::FileChanged { .. }]));
    assert_eq!(announced.take(), replaced.events);
}

/// Version A with `(` and `)` typed and not settled, and what is announced from now on.
fn both_brackets_typed_and_heard() -> (Workspace, Announced) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    type_both_brackets(&workspace);
    announced.take();
    (workspace, announced)
}

/// The event that says the nodes of the example file are those of version C.
fn the_nodes_of_version_c(workspace: &Workspace) -> Event {
    let version = file_text(workspace, &file(A_PATH)).unwrap().version;
    assert!(version.to_string().starts_with("f7dc094e"));
    Event::FileSettled {
        file: file(A_PATH),
        version,
    }
}

/// A line end is typed while `settle` parses version C. The parse is of a text the file no longer
/// has, so it is dropped. That the edit gets in at all shows that `settle` holds no lock then.
#[test]
fn a_text_that_moved_on_during_the_parse_is_not_recorded() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let workspace = Arc::new(workspace);
    disk.write(A_PATH, VERSION_A);
    let at = id_at(&workspace, A_PATH, AT);
    type_both_brackets(&workspace);
    let typist = Arc::clone(&workspace);
    parses.during_the_next(move || type_in(&typist, A_PATH, 0..0, "\n"));

    assert_eq!(settle_a(&workspace), Settled::TextMovedOn);

    let text = file_text(&workspace, &file(A_PATH)).unwrap().text;
    assert_eq!(text.len(), 1 + 1048);
    assert_eq!(settle_a(&workspace), Settled::Recorded);
    replace(&workspace, &at, AT_RENAMED).unwrap();
}

/// A command settles the file while `settle` parses the same text: there is nothing left to do.
#[test]
fn a_file_settled_during_the_parse_is_left_alone() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let workspace = Arc::new(workspace);
    disk.write(A_PATH, VERSION_A);
    let now = id_at(&workspace, A_PATH, NOW);
    type_both_brackets(&workspace);
    let agent = Arc::clone(&workspace);
    parses.during_the_next(move || {
        changed_node(replace(&agent, &now, NOW_COMMENTED));
    });

    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    assert_eq!(node_count(&workspace, A_PATH), 118);
}

#[test]
fn a_query_before_settle_answers_and_keeps_nothing() {
    let (workspace, _disk) = over_version_a();
    type_both_brackets(&workspace);

    assert_eq!(node_count(&workspace, A_PATH), 118);
    let at_in_c = id_at(&workspace, A_PATH, AT);
    let read_in_c = read(&workspace, A_PATH, &at_in_c).unwrap();
    assert!(read_in_c.text.starts_with("pub fn at("));

    // The line end parses, but C was never recorded, so its ids lead nowhere.
    type_in(&workspace, A_PATH, 0..0, "\n");
    let refused = Err(read_again(ReadAgain::VersionNotKept));
    assert_eq!(read(&workspace, A_PATH, &at_in_c), refused);
    assert_eq!(settle_a(&workspace), Settled::Recorded);
    assert_eq!(read(&workspace, A_PATH, &at_in_c), refused);
}

/// An id a query gave before `settle` is good after it, when nobody typed between.
#[test]
fn an_id_read_before_settle_is_good_after_it() {
    let (workspace, _disk) = over_version_a();
    type_both_brackets(&workspace);
    let at_in_c = id_at(&workspace, A_PATH, AT);

    settle_a(&workspace);

    replace(&workspace, &at_in_c, AT_RENAMED).unwrap();
}

#[test]
fn a_command_settles_first() {
    let (workspace, _disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    let at = id_at(&workspace, A_PATH, AT);
    type_both_brackets(&workspace);

    replace(&workspace, &at, AT_RENAMED).unwrap();

    let now = changed_node(replace(&workspace, &now, NOW_COMMENTED));
    assert!(now.text.contains("self.time()"));
}

/// The replace is refused, and still it leaves the file settled: `settle` finds nothing to do, and
/// an id of version C is followed through a later edit.
#[test]
fn a_refused_command_keeps_the_settled_file() {
    let (workspace, _disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    type_both_brackets(&workspace);
    let at_in_c = id_at(&workspace, A_PATH, AT);

    changed_node(replace(&workspace, &now, NOW_COMMENTED));

    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
    type_in(&workspace, A_PATH, 0..0, "\n");
    replace(&workspace, &at_in_c, AT_RENAMED).unwrap();
}

/// The text of version A after `command`, on the node at `position`, was run over both brackets typed
/// and not settled, with a line end typed during its first parse. If the command holds its lock while
/// it parses what was typed, the line end never gets in and the test hangs.
fn text_after_a_key_typed_while_it_settles(
    position: u32,
    command: impl FnOnce(&Workspace, HeldNode),
) -> String {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let workspace = Arc::new(workspace);
    disk.write(A_PATH, VERSION_A);
    let node = id_at(&workspace, A_PATH, position);
    type_both_brackets(&workspace);
    let typist = Arc::clone(&workspace);
    parses.during_the_next(move || type_in(&typist, A_PATH, 0..0, "\n"));

    command(&workspace, node);

    file_text(&workspace, &file(A_PATH)).unwrap().text
}

#[test]
fn a_key_gets_in_while_a_replace_settles() {
    let text = text_after_a_key_typed_while_it_settles(AT, |workspace, at| {
        replace(workspace, &at, AT_RENAMED).unwrap();
    });

    assert!(text.starts_with('\n'));
    assert!(text.contains("self.time()"));
    assert!(text.contains(AT_RENAMED));
}

#[test]
fn a_key_gets_in_while_an_insert_settles() {
    let text = text_after_a_key_typed_while_it_settles(AT, |workspace, at| {
        let insert = InsertNodeRequest {
            file: file(A_PATH),
            beside: Beside::After(at),
            text: "fn more() {}".to_string(),
            author: AGENT,
        };
        insert_node(workspace, &insert).unwrap();
    });

    assert!(text.starts_with('\n'));
    assert!(text.contains("fn more() {}"));
}

#[test]
fn a_key_gets_in_while_a_delete_settles() {
    let text = text_after_a_key_typed_while_it_settles(AT, |workspace, at| {
        let delete = DeleteNodeRequest {
            file: file(A_PATH),
            node: at,
            author: AGENT,
        };
        delete_node(workspace, &delete).unwrap();
    });

    assert!(text.starts_with('\n'));
    assert!(!text.contains("fn at("));
}

/// The key changed the file after the agent read it, so the file is not deleted.
#[test]
fn a_key_gets_in_while_the_delete_of_a_file_settles() {
    let text = text_after_a_key_typed_while_it_settles(0, |workspace, whole_file| {
        let delete = DeleteFileRequest {
            file: file(A_PATH),
            node: whole_file,
            author: AGENT,
        };
        delete_file(workspace, &delete).unwrap_err();
    });

    assert!(text.starts_with('\n'));
}

#[test]
fn a_key_gets_in_while_the_lines_of_a_node_are_opened() {
    let text = text_after_a_key_typed_while_it_settles(AT, |workspace, at| {
        let lines = WholeLinesRequest {
            file: file(A_PATH),
            node: at,
        };
        // Lines 28 to 31 of version A, one further down.
        let opened = open_lines(workspace, &lines).unwrap();
        assert_eq!(opened.lines.lines, (29, 32));
    });

    assert!(text.starts_with('\n'));
}

/// Has a line end typed at the start of the file during each of the next `keys` parses.
fn type_during_each_of_the_next_parses(
    workspace: &Arc<Workspace>,
    parses: &Arc<ParsesCounted>,
    keys: usize,
) {
    if keys == 0 {
        return;
    }
    let (typist, later) = (Arc::clone(workspace), Arc::clone(parses));
    parses.during_the_next(move || {
        type_in(&typist, A_PATH, 0..0, "\n");
        type_during_each_of_the_next_parses(&typist, &later, keys - 1);
    });
}

/// Somebody types faster than the file is parsed, so each of the first parses is of a text that has moved
/// on. The command settles again, still with no lock held: if it does not, the test hangs.
#[test]
fn three_keys_get_in_while_a_replace_settles() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    let (workspace, parses) = (Arc::new(workspace), Arc::new(parses));
    disk.write(A_PATH, VERSION_A);
    let at = id_at(&workspace, A_PATH, AT);
    type_both_brackets(&workspace);
    type_during_each_of_the_next_parses(&workspace, &parses, 3);

    replace(&workspace, &at, AT_RENAMED).unwrap();

    let text = file_text(&workspace, &file(A_PATH)).unwrap().text;
    assert!(text.starts_with("\n\n\n"));
    assert!(text.contains(AT_RENAMED));
}

/// Every command and query that takes a node inside is refused while the text is broken, with who typed
/// last, and none of them changes the text.
#[test]
fn whatever_names_a_node_inside_is_refused_while_the_text_is_broken() {
    let (workspace, disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    let file_node_of_a = id_at(&workspace, A_PATH, 0);
    type_the_opening_bracket(&workspace);
    type_as(&workspace, A_PATH, 0..0, "\n", AGENT);
    let before = file_text(&workspace, &file(A_PATH)).unwrap();
    let refused = not_parsing(A_PATH, AGENT);

    assert_eq!(node_count(&workspace, A_PATH), 1);
    assert_eq!(read(&workspace, A_PATH, &at), Err(refused.clone()));
    let lines = WholeLinesRequest {
        file: file(A_PATH),
        node: at.clone(),
    };
    assert_eq!(whole_lines(&workspace, &lines), Err(refused.clone()));
    assert_eq!(replace(&workspace, &at, "x"), Err(refused.clone()));
    let insert = InsertNodeRequest {
        file: file(A_PATH),
        beside: Beside::After(at.clone()),
        text: "fn more() {}".to_string(),
        author: AGENT,
    };
    assert_eq!(insert_node(&workspace, &insert), Err(refused.clone()));
    let delete = DeleteNodeRequest {
        file: file(A_PATH),
        node: at,
        author: AGENT,
    };
    assert_eq!(delete_node(&workspace, &delete), Err(refused));
    // The file's own node is there to be deleted, and this id is of an older text.
    let delete_all = DeleteFileRequest {
        file: file(A_PATH),
        node: file_node_of_a,
        author: AGENT,
    };
    let changed = delete_file(&workspace, &delete_all);
    assert!(matches!(changed, Err(Refusal::NodeChanged { .. })));

    assert_eq!(file_text(&workspace, &file(A_PATH)).unwrap(), before);
    assert_eq!(disk.read(A_PATH).unwrap(), VERSION_A);
}

/// The other commands and the last query that name a node, over typed edits not settled.
#[test]
fn inserts_deletes_and_whole_lines_work_on_the_text_as_typed() {
    let (workspace, disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_both_brackets(&workspace);
    type_in(&workspace, A_PATH, 0..0, "\n");

    let lines = WholeLinesRequest {
        file: file(A_PATH),
        node: at.clone(),
    };
    // Lines 28 to 31 of version A, one further down.
    assert_eq!(whole_lines(&workspace, &lines).unwrap().lines, (29, 32));

    let insert = InsertNodeRequest {
        file: file(A_PATH),
        beside: Beside::After(at.clone()),
        text: "fn more() {}".to_string(),
        author: AGENT,
    };
    insert_node(&workspace, &insert).unwrap();
    type_in(&workspace, A_PATH, 0..0, "\n");
    let delete = DeleteNodeRequest {
        file: file(A_PATH),
        node: at,
        author: AGENT,
    };
    assert!(
        delete_node(&workspace, &delete)
            .unwrap()
            .text
            .contains("fn at(")
    );
    type_in(&workspace, A_PATH, 0..0, "\n");
    let delete_all = DeleteFileRequest {
        file: file(A_PATH),
        node: id_at(&workspace, A_PATH, 0),
        author: AGENT,
    };
    delete_file(&workspace, &delete_all).unwrap();
    assert_eq!(disk.read(A_PATH), None);
}

/// Five edits in four places, one of them a delete of text typed just before, and none settled.
/// Every id read before them says what became of its node, in a query before `settle` and after it.
#[test]
fn ids_are_followed_through_several_typed_edits_in_different_places() {
    let (workspace, _disk) = over_version_a();
    let in_a = list(&workspace, A_PATH).unwrap();
    let id_of = |first_line: &str| {
        let line = in_a.iter().rev().find(|line| line.first_line == first_line);
        held(line.unwrap().id)
    };
    let at = id_at(&workspace, A_PATH, AT);
    let now = id_at(&workspace, A_PATH, NOW);
    let self_time = id_of("self.time");
    let doc_of_at = id_of("/// A clock that always says `time`.");

    type_both_brackets(&workspace);
    type_in(&workspace, A_PATH, 0..0, "// Checked by hand.\n");
    let doc = "/// A clock that always says `time`.\n    ";
    let start_of_doc = "// Checked by hand.\n".len() + VERSION_A.find(doc).unwrap();
    type_in(
        &workspace,
        A_PATH,
        start_of_doc..start_of_doc + doc.len(),
        "",
    );
    // `by hand` goes from the comment typed above.
    type_in(&workspace, A_PATH, 10..18, "");
    let end = file_text(&workspace, &file(A_PATH)).unwrap().text.len();
    type_in(&workspace, A_PATH, end..end, "\nstruct Last;\n");

    let assert_followed = || {
        let texts = |node: &HeldNode| read(&workspace, A_PATH, node).map(|now| now.text);
        let at_in_a = "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }";
        assert_eq!(texts(&at).unwrap(), at_in_a);
        assert_eq!(texts(&self_time).unwrap(), "self.time");
        assert_eq!(
            texts(&now).unwrap(),
            "fn now(&self) -> SystemTime {\n        self.time()\n    }"
        );
        assert_eq!(texts(&doc_of_at), Err(Refusal::NodeGone));
    };
    assert_followed();
    assert_eq!(settle_a(&workspace), Settled::Recorded);
    assert_followed();

    changed_node(replace(&workspace, &now, NOW_COMMENTED));
    replace(&workspace, &at, AT_RENAMED).unwrap();
}

/// Typed text taken out again gives version A once more, and every id read in A counts again,
/// before the file is settled and after it.
#[test]
fn ids_count_again_when_the_text_comes_back() {
    let (workspace, _disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    let at = id_at(&workspace, A_PATH, AT);
    type_both_brackets(&workspace);
    settle_a(&workspace);

    let both = AFTER_SELF_TIME..AFTER_SELF_TIME + 2;
    type_in(&workspace, A_PATH, both, "");
    let read_before = read(&workspace, A_PATH, &now).unwrap();
    assert_eq!(settle_a(&workspace), Settled::Recorded);

    assert_eq!(read_before.id.position, NOW);
    assert_eq!(id_at(&workspace, A_PATH, NOW), now);
    replace(&workspace, &now, NOW_COMMENTED).unwrap();
    replace(&workspace, &at, AT_RENAMED).unwrap();
}

/// The same without a `settle` on the way: from A straight back to A.
#[test]
fn ids_count_on_when_nothing_was_settled_on_the_way_back() {
    let (workspace, _disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    type_the_opening_bracket(&workspace);
    type_in(&workspace, A_PATH, AFTER_SELF_TIME..AFTER_SELF_TIME + 1, "");

    replace(&workspace, &now, NOW_COMMENTED).unwrap();
}

#[test]
fn a_file_that_never_parsed_is_one_node() {
    let (workspace, _disk) = over(BROKEN_PATH, BROKEN);
    assert_eq!(node_count(&workspace, BROKEN_PATH), 1);

    type_in(&workspace, BROKEN_PATH, 3..3, "a");

    assert_eq!(node_count(&workspace, BROKEN_PATH), 1);
    let settled = settle(&workspace, &file(BROKEN_PATH));
    assert_eq!(settled, Ok(Settled::NotParsing));
    let file_node = id_at(&workspace, BROKEN_PATH, 0);
    let whole = read(&workspace, BROKEN_PATH, &file_node).unwrap();
    assert_eq!(whole.text, "fn a(");

    let request = ReplaceNodeRequest {
        file: file(BROKEN_PATH),
        node: file_node,
        text: "fn b(".to_string(),
        author: AGENT,
    };
    replace_node(&workspace, &request).unwrap();
}

#[test]
fn a_file_that_never_parsed_gets_its_nodes_once_it_does() {
    let (workspace, _disk) = over(BROKEN_PATH, BROKEN);
    type_in(&workspace, BROKEN_PATH, 3..4, "a() {}");

    let settled = settle(&workspace, &file(BROKEN_PATH));

    assert_eq!(settled, Ok(Settled::Recorded));
    assert!(node_count(&workspace, BROKEN_PATH) > 1);
    let inside = id_at(&workspace, BROKEN_PATH, 1);
    // From now on it is a file that parsed.
    type_in(&workspace, BROKEN_PATH, 0..0, "(");
    let refused = Err(not_parsing(BROKEN_PATH, Author::Person));
    assert_eq!(read(&workspace, BROKEN_PATH, &inside), refused);
}

#[test]
fn discarding_broken_typed_text_gives_the_disks_text_back() {
    let (workspace, _disk) = over_version_a();
    type_the_opening_bracket(&workspace);

    let discard = DiscardEditsRequest {
        file: file(A_PATH),
        author: Author::Person,
    };
    discard_edits(&workspace, &discard).unwrap();

    assert_eq!(node_count(&workspace, A_PATH), 116);
    assert_eq!(settle_a(&workspace), Settled::NothingToSettle);
}

/// The disk's text comes in over typed edits that parse. They are settled first, so an id from
/// before them is followed as far as the disk's change, which is a guess.
#[test]
fn a_change_from_the_disk_settles_the_typed_edits_first() {
    let (workspace, disk) = over_version_a();
    let now = id_at(&workspace, A_PATH, NOW);
    type_both_brackets(&workspace);
    save(&workspace);
    disk.write(A_PATH, &VERSION_D);

    // The query takes the disk's text in for its own answer, and the command keeps it.
    let changed_outside = read_again(ReadAgain::ChangedOutside);
    assert_eq!(read(&workspace, A_PATH, &now), Err(changed_outside.clone()));
    assert_eq!(
        replace(&workspace, &now, NOW_COMMENTED),
        Err(changed_outside.clone())
    );
    assert_eq!(read(&workspace, A_PATH, &now), Err(changed_outside));
}

/// The same over text that does not parse: nothing leads across it, so the steps start again at the
/// disk's text.
#[test]
fn a_change_from_the_disk_over_broken_typed_text_starts_the_steps_again() {
    let (workspace, disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_the_opening_bracket(&workspace);
    save(&workspace);
    disk.write(A_PATH, &VERSION_D);

    let refused = replace(&workspace, &at, AT_RENAMED);

    assert_eq!(refused, Err(read_again(ReadAgain::VersionNotKept)));
    let now_in_d = list(&workspace, A_PATH).unwrap();
    let now = now_in_d
        .iter()
        .find(|line| line.first_line.starts_with("fn now("));
    replace(&workspace, &held(now.unwrap().id), NOW_COMMENTED).unwrap();
}

#[test]
fn a_rename_in_one_language_keeps_what_is_not_settled() {
    let (workspace, _disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_the_opening_bracket(&workspace);
    let renamed = "src/renamed.rs";
    rename(&workspace, renamed);

    let refused = Err(not_parsing(renamed, Author::Person));
    assert_eq!(read(&workspace, renamed, &at), refused);

    let after_the_first = AFTER_SELF_TIME + 1;
    type_in(&workspace, renamed, after_the_first..after_the_first, ")");
    assert_eq!(settle(&workspace, &file(renamed)), Ok(Settled::Recorded));
    assert_eq!(read(&workspace, renamed, &at).unwrap().id.position, AT);
}

#[test]
fn a_rename_to_another_language_starts_the_steps_again() {
    let (workspace, _disk) = over_version_a();
    let at = id_at(&workspace, A_PATH, AT);
    type_the_opening_bracket(&workspace);
    let renamed = "src/renamed.txt";
    rename(&workspace, renamed);

    assert_eq!(node_count(&workspace, renamed), 1);
    assert_eq!(
        settle(&workspace, &file(renamed)),
        Ok(Settled::NothingToSettle)
    );
    let refused = Err(read_again(ReadAgain::VersionNotKept));
    assert_eq!(read(&workspace, renamed, &at), refused);
}

#[test]
fn a_save_does_not_ask_for_a_parse() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    type_the_opening_bracket(&workspace);
    let parsed = parses.so_far();

    assert_eq!(unsaved_files(&workspace).unwrap().len(), 1);
    save(&workspace);

    assert_eq!(disk.read(A_PATH).unwrap().len(), 1047);
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
    assert_eq!(parses.so_far(), parsed);
    // Saved is not settled.
    assert_eq!(settle_a(&workspace), Settled::NotParsing);
}

#[test]
fn only_a_change_and_a_rename_ask_to_settle_a_file() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let renamed = "src/renamed.rs";
    let person = Author::Person;

    type_in(
        &workspace,
        A_PATH,
        AFTER_SELF_TIME..AFTER_SELF_TIME,
        "_given",
    );
    rename(&workspace, renamed);
    save(&workspace);
    let delete = DeleteFileRequest {
        file: file(renamed),
        node: id_at(&workspace, renamed, 0),
        author: person,
    };
    delete_file(&workspace, &delete).unwrap();
    let create = CreateFileRequest {
        file: file("src/new.rs"),
        text: "fn new() {}\n".to_string(),
        author: person,
    };
    create_file(&workspace, &create).unwrap();

    let events = announced.take();
    let to_settle: Vec<_> = events.iter().map(Event::file_to_settle).collect();
    // What was typed in, renamed, saved, settled by the delete, deleted and made, in that order.
    assert_eq!(
        to_settle,
        [
            Some(&file(A_PATH)),
            Some(&file(renamed)),
            None,
            None,
            None,
            None
        ]
    );
}

#[test]
fn the_refusal_says_who_typed_last() {
    assert_eq!(
        not_parsing(A_PATH, Author::Person).text(),
        "src/platform/adapters/fixed_clock.rs does not parse as it stands; person changed it last."
    );
}
