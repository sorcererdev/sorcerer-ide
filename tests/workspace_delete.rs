//! `delete_node` in `workspace` (§5.2, §5.3 and §5.5): a node goes with what leads it, the
//! comment after it and their whole lines, no blank line is left doubled or stranded, and the ids
//! of the nodes around it go on working.

mod support;

use std::cell::Cell;
use std::iter;
use std::sync::LazyLock;

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, Deleted, delete_node};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, Inserted, insert_node};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::{
    Author, Beside, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal, short_id,
};
use support::{
    A_PATH, AGREE_TEST, CLOCK_A, CLOCK_B, CLOCK_C, CLOCK_D, CLOCK_PATH, VERSION_A, file_changed,
    held,
};

/// The path of the small files the tests write out whole.
const SMALL: &str = "src/small.rs";

/// Nodes of version A of `tests/clock.rs`, by their position.
const SYSTEM_CLOCK_USE: u32 = 36;
const START_CONSTANT: u32 = 59;
const U64_OF_THE_CONSTANT: u32 = 61;
const SECOND_TEST: u32 = 113;
const THIRD_TEST: u32 = 188;

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn workspace_with(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

fn all_nodes(workspace: &Workspace, path: &str) -> Vec<NodeLine> {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request).unwrap()
}

/// The id of the node at `position` in the file as it is now.
fn id_at(workspace: &Workspace, path: &str, position: u32) -> NodeId {
    all_nodes(workspace, path)[position as usize].id
}

/// The position of the outermost node whose first line is `first_line`, in the small file.
fn position_of(workspace: &Workspace, first_line: &str) -> u32 {
    all_nodes(workspace, SMALL)
        .into_iter()
        .skip(2)
        .find(|line| line.first_line == first_line)
        .unwrap_or_else(|| panic!("no node starts with {first_line:?}"))
        .id
        .position
}

fn insert(
    workspace: &Workspace,
    path: &str,
    beside: Beside,
    text: &str,
) -> Result<Inserted, Refusal> {
    let request = InsertNodeRequest {
        file: file(path),
        beside,
        text: text.to_string(),
        author: Author::Person,
    };
    insert_node(workspace, &request)
}

/// Inserts beside the node at `position` of the file as it is now.
fn insert_at(
    workspace: &Workspace,
    path: &str,
    side: fn(HeldNode) -> Beside,
    position: u32,
    text: &str,
) -> Result<Inserted, Refusal> {
    let node = held(id_at(workspace, path, position));
    insert(workspace, path, side(node), text)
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

fn save(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

fn read(workspace: &Workspace, path: &str, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node,
    };
    read_node(workspace, &request)
}

/// The whole text as the workspace holds it: node 0.
fn text_now(workspace: &Workspace, path: &str) -> String {
    let whole = held(id_at(workspace, path, 0));
    read(workspace, path, whole).unwrap().text
}

fn delete(workspace: &Workspace, path: &str, node: HeldNode) -> Result<Deleted, Refusal> {
    let request = DeleteNodeRequest {
        file: file(path),
        node,
        author: Author::Person,
    };
    delete_node(workspace, &request)
}

/// The small file `before` in a workspace of its own, after the node whose first line is `node`
/// was deleted, and the reply.
fn small_file_without(before: &str, node: &str) -> (String, Deleted) {
    let (workspace, _disk) = workspace_with(SMALL, before);
    let position = position_of(&workspace, node);
    let node = held(id_at(&workspace, SMALL, position));
    let deleted = delete(&workspace, SMALL, node).unwrap();
    (text_now(&workspace, SMALL), deleted)
}

/// The same, after the first node of the kind `kind` was deleted: a node that starts with the same
/// line as the one around it can only be told from it by its kind.
fn small_file_without_the_first(before: &str, kind: &str) -> (String, Deleted) {
    let (workspace, _disk) = workspace_with(SMALL, before);
    let node = all_nodes(&workspace, SMALL)
        .into_iter()
        .find(|line| line.kind == kind)
        .unwrap();
    let deleted = delete(&workspace, SMALL, held(node.id)).unwrap();
    (text_now(&workspace, SMALL), deleted)
}

#[test]
fn steps_3_and_4_of_the_example() {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let third_test = id_at(&workspace, CLOCK_PATH, THIRD_TEST);
    let system_clock_use = id_at(&workspace, CLOCK_PATH, SYSTEM_CLOCK_USE);
    assert_eq!(short_id(&third_test), "188@f5742195.88cb94e6");
    assert_eq!(short_id(&system_clock_use), "36@f5742195.92a6b6e9");
    insert_at(
        &workspace,
        CLOCK_PATH,
        Beside::After,
        SECOND_TEST,
        AGREE_TEST,
    )
    .unwrap();
    let version_b = id_at(&workspace, CLOCK_PATH, 0).version;

    let deleted = delete(&workspace, CLOCK_PATH, held(third_test)).unwrap();

    let c = all_nodes(&workspace, CLOCK_PATH);
    let version_c = c[0].id.version;
    assert_eq!(deleted.lines, (45, 50));
    assert_eq!(
        deleted.text,
        "#[test]
fn the_system_clock_gives_a_time_after_this_code_was_written() {
    let clock: &dyn Clock = &SystemClock;

    assert!(clock.now() > SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026));
}"
    );
    assert_eq!(version_b, Text::new(CLOCK_B).version());
    assert_eq!(version_c, Text::new(CLOCK_C).version());
    let to_the_end = Edit::Exact {
        range: CLOCK_C.len()..CLOCK_B.len(),
        text: String::new(),
    };
    let change = Change {
        edits: vec![to_the_end],
    };
    assert_eq!(
        deleted.events,
        [file_changed(CLOCK_PATH, CLOCK_B, change, 2, Author::Person)]
    );
    assert!(version_b.to_string().starts_with("6710f452"));
    assert!(version_c.to_string().starts_with("21a77f4e"));
    let c_text = text_now(&workspace, CLOCK_PATH);
    assert_eq!(c_text, CLOCK_C);
    assert_eq!((c_text.lines().count(), c_text.len()), (43, 1_542));
    assert_eq!(c.len(), 231);

    let deleted = delete(&workspace, CLOCK_PATH, held(system_clock_use)).unwrap();

    let d = all_nodes(&workspace, CLOCK_PATH);
    assert_eq!(deleted.lines, (9, 9));
    assert_eq!(
        deleted.text,
        "use sorcerer_ide::platform::adapters::system_clock::SystemClock;"
    );
    let d_text = text_now(&workspace, CLOCK_PATH);
    assert_eq!(d_text, CLOCK_D);
    assert_eq!((d_text.lines().count(), d_text.len()), (42, 1_477));
    assert_eq!(d.len(), 221);
    assert_eq!(short_id(&d[103].id), "103@9b0ae4ec.5ba67b5e");
    assert_eq!(disk.read(CLOCK_PATH).as_deref(), Some(CLOCK_A));
}

const THREE_METHODS: &str =
    "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n";
const ENUM_WITH_A_DOC: &str = "enum E {\n    /// One.\n    A,\n    B,\n}\n";
const FIELD_WITH_COMMENT: &str = "struct S {\n    a: u8, // why\n    b: u8,\n}\n";

#[test]
fn what_a_delete_leaves() {
    let table = [
        (
            THREE_METHODS,
            "fn a() {}",
            "impl D {\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n",
        ),
        (
            THREE_METHODS,
            "fn b() {}",
            "impl D {\n    fn a() {}\n\n    fn c() {}\n}\n",
        ),
        (
            THREE_METHODS,
            "fn c() {}",
            "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n",
        ),
        // An attribute named by its own id goes alone.
        (
            THREE_METHODS,
            "#[inline]",
            "impl D {\n    fn a() {}\n\n    fn b() {}\n\n    fn c() {}\n}\n",
        ),
        (
            "enum E {\n    A,\n\n    #[cfg(x)]\n    B,\n}\n",
            "#[cfg(x)]",
            "enum E {\n    A,\n\n    B,\n}\n",
        ),
        // An only child takes the blank lines on both sides.
        (
            "impl D {\n\n    fn a() {}\n\n}\n",
            "fn a() {}",
            "impl D {\n}\n",
        ),
        (
            "use a;\nuse b;\n\nfn c() {}\n",
            "use b;",
            "use a;\n\nfn c() {}\n",
        ),
        ("use a;\n\nfn c() {}\n", "use a;", "fn c() {}\n"),
        (
            "//! Doc.\n\nuse a;\n\nfn c() {}\n",
            "use a;",
            "//! Doc.\n\nfn c() {}\n",
        ),
        (
            "fn a() {}\n\n\n\nfn b() {}\n\n\nfn c() {}\n",
            "fn b() {}",
            "fn a() {}\n\n\nfn c() {}\n",
        ),
        ("fn a() {}\n\nfn b() {}", "fn b() {}", "fn a() {}\n"),
        (
            "fn a() {}\r\n\r\nfn b() {}\r\n\r\nfn c() {}\r\n",
            "fn b() {}",
            "fn a() {}\r\n\r\nfn c() {}\r\n",
        ),
        ("fn a() {}\n", "fn a() {}", ""),
        (ENUM_WITH_A_DOC, "A", "enum E {\n    B,\n}\n"),
        (FIELD_WITH_COMMENT, "a: u8", "struct S {\n    b: u8,\n}\n"),
        // The known limit: a blank line ends the lead, so the `#[test]` stays and is now `b`'s.
        (
            "#[test]\n\nfn a() {}\n\nfn b() {}\n",
            "fn a() {}",
            "#[test]\n\nfn b() {}\n",
        ),
    ];
    for (before, node, after) in table {
        assert_eq!(
            small_file_without(before, node).0,
            after,
            "{node} of {before}"
        );
    }
}

/// The Rust grammar has a match arm's attribute inside the arm, as its first child, where that of a
/// function or a variant stands beside it. The blank line above the arm is not the attribute's.
#[test]
fn the_attribute_of_a_match_arm_deleted_alone() {
    let before = "fn main() {\n    match 1 {\n        1 => {}\n\n        #[cfg(x)]\n        _ => {}\n    }\n}\n";

    let (after, deleted) = small_file_without_the_first(before, "attribute_item");

    assert_eq!(deleted.text, "        #[cfg(x)]");
    assert_eq!(
        after,
        "fn main() {\n    match 1 {\n        1 => {}\n\n        _ => {}\n    }\n}\n"
    );
}

/// The `if_expression` is all of its `expression_statement`, so either id deletes the statement and
/// its attribute. Were the attribute left behind, it would apply to `g();`.
#[test]
fn a_node_that_is_all_of_its_parent_goes_as_its_parent_does() {
    let before = "fn f() {\n    #[cfg(x)]\n    if a {\n    }\n    g();\n}\n";

    for kind in ["if_expression", "expression_statement"] {
        let (after, deleted) = small_file_without_the_first(before, kind);

        assert_eq!(after, "fn f() {\n    g();\n}\n", "{kind}");
        assert_eq!(deleted.text, "    #[cfg(x)]\n    if a {\n    }", "{kind}");
        assert_eq!(deleted.lines, (2, 4), "{kind}");
    }
}

#[test]
fn a_variant_deleted_by_its_name_takes_its_doc_comment() {
    let (after, deleted) = small_file_without_the_first(ENUM_WITH_A_DOC, "identifier");

    assert_eq!(after, "enum E {\n    B,\n}\n");
    assert_eq!(deleted.text, "    /// One.\n    A,");
}

#[test]
fn a_node_that_is_all_of_its_parent_leaves_one_side_s_blank_lines() {
    let before = "fn f() {\n    a();\n\n    if b {\n    }\n\n    g();\n}\n";

    let (after, _) = small_file_without_the_first(before, "if_expression");

    assert_eq!(after, "fn f() {\n    a();\n\n    g();\n}\n");
}

/// Without a final line end `fn a() {}` is all of `source_file` too, but it does not stand for the
/// file, which cannot be deleted.
#[test]
fn an_item_that_is_all_of_its_file_does_not_stand_for_the_file() {
    let (after, deleted) = small_file_without_the_first("fn a() {}", "function_item");
    assert_eq!(after, "");
    assert_eq!(deleted.text, "fn a() {}");

    for root in [0, 1] {
        let refusal = Asked::at(SMALL, "fn a() {}", root).refusal();
        assert_eq!(refusal, Refusal::NothingBesideTheRoot);
    }
}

#[test]
fn the_reply_shows_all_that_went() {
    let (_, field) = small_file_without(FIELD_WITH_COMMENT, "a: u8");
    assert_eq!(field.text, "    a: u8, // why");
    assert_eq!(field.lines, (2, 2));

    let (_, variant) = small_file_without(ENUM_WITH_A_DOC, "A");
    assert_eq!(variant.text, "    /// One.\n    A,");
    assert_eq!(variant.lines, (2, 3));
}

/// A delete about to be asked for: the node `node` of the file at `path`.
struct Asked {
    workspace: Workspace,
    path: &'static str,
    node: HeldNode,
}

impl Asked {
    /// The node at `position` of `text`, in a workspace of its own.
    fn at(path: &'static str, text: &str, position: u32) -> Asked {
        let (workspace, _disk) = workspace_with(path, text);
        let node = held(id_at(&workspace, path, position));
        Asked {
            workspace,
            path,
            node,
        }
    }

    /// The node of the small file `text` whose first line is `node`.
    fn of_small(text: &str, node: &str) -> Asked {
        let (workspace, _disk) = workspace_with(SMALL, text);
        Asked::at(SMALL, text, position_of(&workspace, node))
    }

    fn refusal(&self) -> Refusal {
        delete(&self.workspace, self.path, self.node.clone()).unwrap_err()
    }

    /// The id of the node now at `position` of the file.
    fn id_at(&self, position: u32) -> NodeId {
        id_at(&self.workspace, self.path, position)
    }
}

fn nodes_that_share_a_line() -> [Asked; 3] {
    [
        Asked::at(CLOCK_PATH, CLOCK_A, U64_OF_THE_CONSTANT),
        Asked::of_small("fn a() {} fn b() {}", "fn a() {}"),
        Asked::of_small(FIELD_WITH_COMMENT, "// why"),
    ]
}

fn roots() -> [Asked; 3] {
    [
        Asked::at(CLOCK_PATH, CLOCK_A, 0),
        Asked::at(CLOCK_PATH, CLOCK_A, 1),
        Asked::at("notes.txt", "one\ntwo\n", 0),
    ]
}

/// The `2` of `1 + 2`, on a line of its own.
fn half_of_a_sum() -> Asked {
    Asked::of_small("fn a() -> u8 {\n    1 +\n        2\n}\n", "2")
}

/// The second test of `tests/clock.rs` as read before its block was replaced.
fn a_changed_test() -> Asked {
    let asked = Asked::at(CLOCK_PATH, CLOCK_A, SECOND_TEST);
    let its_block = all_nodes(&asked.workspace, CLOCK_PATH)
        .into_iter()
        .skip(SECOND_TEST as usize)
        .find(|line| line.kind == "block")
        .unwrap();
    replace(
        &asked.workspace,
        CLOCK_PATH,
        held(its_block.id),
        "{\n    assert!(true);\n}",
    )
    .unwrap();
    asked
}

/// The second test of `tests/clock.rs`, already deleted.
fn a_deleted_test() -> Asked {
    let asked = Asked::at(CLOCK_PATH, CLOCK_A, SECOND_TEST);
    delete(&asked.workspace, CLOCK_PATH, asked.node.clone()).unwrap();
    asked
}

/// The second test of `tests/clock.rs`, after a function was added at the end of the file by
/// another program.
fn a_test_in_a_file_changed_outside() -> Asked {
    let (workspace, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let node = held(id_at(&workspace, CLOCK_PATH, SECOND_TEST));
    insert_at(
        &workspace,
        CLOCK_PATH,
        Beside::After,
        SECOND_TEST,
        AGREE_TEST,
    )
    .unwrap();
    save(&workspace);
    disk.write(CLOCK_PATH, &format!("{CLOCK_B}\nfn at_the_end() {{}}\n"));
    Asked {
        workspace,
        path: CLOCK_PATH,
        node,
    }
}

#[test]
fn a_node_that_shares_its_line_is_refused() {
    let [
        u64_of_the_constant,
        one_of_two_functions,
        comment_after_a_field,
    ] = nodes_that_share_a_line();

    let constant = u64_of_the_constant.id_at(START_CONSTANT);
    assert_eq!(
        u64_of_the_constant.refusal(),
        Refusal::SharesALine { around: constant }
    );
    let source_file = one_of_two_functions.id_at(1);
    assert_eq!(
        one_of_two_functions.refusal(),
        Refusal::SharesALine {
            around: source_file
        }
    );
    let fields = all_nodes(&comment_after_a_field.workspace, SMALL)
        .into_iter()
        .find(|line| line.kind == "field_declaration_list")
        .unwrap();
    assert_eq!(
        comment_after_a_field.refusal(),
        Refusal::SharesALine { around: fields.id }
    );
}

#[test]
fn the_root_is_refused() {
    for root in roots() {
        let refusal = root.refusal();

        assert_eq!(refusal, Refusal::NothingBesideTheRoot);
        assert_eq!(
            refusal.text(),
            "nothing can be put beside a file's root, or deleted in its place. Give a node inside \
             it; to change the whole file, replace the file's own node; to delete the file, use \
             `delete-file`."
        );
    }
}

#[test]
fn a_delete_that_breaks_the_parse_is_refused() {
    let refusal = half_of_a_sum().refusal();

    assert_eq!(refusal, Refusal::BreaksTheParse);
    assert_eq!(
        refusal.text(),
        "the change would leave the file with a parse error."
    );
}

#[test]
fn a_changed_gone_or_guessed_node_is_refused() {
    let changed = a_changed_test();
    let now = read(&changed.workspace, CLOCK_PATH, changed.node.clone()).unwrap();
    assert!(now.text.ends_with("{\n    assert!(true);\n}"));
    assert_eq!(changed.refusal(), Refusal::NodeChanged { now });

    assert_eq!(a_deleted_test().refusal(), Refusal::NodeGone);

    assert_eq!(
        a_test_in_a_file_changed_outside().refusal(),
        Refusal::ReadAgain(ReadAgain::ChangedOutside)
    );
}

/// An agent with an old id of the file hears that the file changed, not that it is the root.
#[test]
fn the_id_is_judged_before_the_place() {
    let asked = Asked::at(CLOCK_PATH, CLOCK_A, 0);
    let second_test = held(asked.id_at(SECOND_TEST));
    delete(&asked.workspace, CLOCK_PATH, second_test).unwrap();

    let refusal = asked.refusal();

    assert!(
        matches!(refusal, Refusal::NodeChanged { .. }),
        "{refusal:?}"
    );
}

#[test]
fn a_refused_delete_changes_nothing() {
    let others = [
        half_of_a_sum(),
        a_changed_test(),
        a_deleted_test(),
        a_test_in_a_file_changed_outside(),
    ];
    let all = nodes_that_share_a_line()
        .into_iter()
        .chain(roots())
        .chain(others);
    for asked in all {
        let state = || {
            (
                text_now(&asked.workspace, asked.path),
                asked.id_at(0).version,
                unsaved_files(&asked.workspace).unwrap(),
            )
        };
        let before = state();

        let refusal = asked.refusal();

        assert_eq!(state(), before, "{refusal:?}");
    }
}

#[test]
fn ids_after_a_delete() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let third_test = held(id_at(&workspace, CLOCK_PATH, THIRD_TEST));
    let whole_file = held(id_at(&workspace, CLOCK_PATH, 0));
    let second_test = held(id_at(&workspace, CLOCK_PATH, SECOND_TEST));
    delete(&workspace, CLOCK_PATH, second_test).unwrap();

    let refused = replace(&workspace, CLOCK_PATH, whole_file, "fn a() {}\n");
    assert!(
        matches!(refused, Err(Refusal::NodeChanged { .. })),
        "{refused:?}"
    );

    replace(&workspace, CLOCK_PATH, third_test, "fn a() {}").unwrap();
    assert!(text_now(&workspace, CLOCK_PATH).ends_with("}\n\n#[test]\nfn a() {}\n"));
}

/// The kinds of node that can lead another in Rust, whose text put back would join another node.
const LEADING_KINDS: [&str; 3] = ["attribute_item", "line_comment", "block_comment"];

/// A file whose every node can be deleted: its nodes as first listed, and the parent of each,
/// which the workspace does not tell.
struct Example {
    path: &'static str,
    text: &'static str,
    nodes: Vec<NodeLine>,
    parents: Vec<Option<usize>>,
}

/// How a delete of one node ended, when it was not refused as sharing a line or as the root.
#[derive(Debug, PartialEq)]
enum Ended {
    Refused,
    BrokeTheParse,
    Deleted(PutBack),
}

/// What became of the deleted text when it was put back beside a neighbour.
#[derive(Debug, PartialEq)]
enum PutBack {
    /// The node leads others, or had no neighbour.
    NotTried,
    /// The neighbour shares its line with other code.
    Refused,
    Done,
}

impl Example {
    fn new(path: &'static str, text: &'static str) -> Example {
        let (workspace, _disk) = workspace_with(path, text);
        let nodes = all_nodes(&workspace, path);
        let parents = parents_in(text);
        assert_eq!(nodes.len(), parents.len(), "{path}");
        Example {
            path,
            text,
            nodes,
            parents,
        }
    }

    /// Deletes the node at `position` in a fresh workspace, checks what is left, and puts the
    /// text back when there is a neighbour to put it beside.
    fn delete_and_put_back(&self, position: usize) -> Ended {
        let (workspace, _disk) = workspace_with(self.path, self.text);
        let node = &self.nodes[position];
        let deleted = match delete(&workspace, self.path, held(node.id)) {
            Ok(deleted) => deleted,
            Err(Refusal::SharesALine { .. } | Refusal::NothingBesideTheRoot) => {
                return Ended::Refused;
            }
            Err(Refusal::BreaksTheParse) => return Ended::BrokeTheParse,
            Err(refusal) => panic!("{}: {refusal:?}", self.says(position)),
        };
        self.check_the_nodes_outside(&workspace, &deleted, position);
        let left = text_now(&workspace, self.path);
        assert_no_stranded_blank_line(&left, &self.says(position));
        Ended::Deleted(self.put_back(&workspace, &deleted, position))
    }

    fn says(&self, position: usize) -> String {
        format!("deleted {:?} of {}", self.nodes[position], self.path)
    }

    /// Every node on lines outside the deleted ones still reads by its first id, unchanged.
    fn check_the_nodes_outside(&self, workspace: &Workspace, deleted: &Deleted, position: usize) {
        let (first, last) = deleted.lines;
        let outside = |line: &&NodeLine| line.lines.1 < first || line.lines.0 > last;
        for other in self.nodes.iter().filter(outside) {
            let now = read(workspace, self.path, held(other.id));
            assert_eq!(
                now.map(|now| now.id.hash),
                Ok(other.id.hash),
                "{}, then read {other:?}",
                self.says(position)
            );
        }
    }

    /// Puts the deleted text back beside the nearest sibling left, and checks that the code is as
    /// it was, blank lines and indents aside.
    fn put_back(&self, workspace: &Workspace, deleted: &Deleted, position: usize) -> PutBack {
        let Some(place) = self.place_beside_a_neighbour(deleted, position) else {
            return PutBack::NotTried;
        };
        match insert(workspace, self.path, place, &deleted.text) {
            Ok(_) => {}
            Err(Refusal::SharesALine { .. }) => return PutBack::Refused,
            Err(refusal) => panic!("{}, then put back: {refusal:?}", self.says(position)),
        }
        let back = text_now(workspace, self.path);
        assert_eq!(
            lines_of_code(&back),
            lines_of_code(self.text),
            "{}",
            self.says(position)
        );
        PutBack::Done
    }

    /// After the nearest sibling above the deleted lines, or before the nearest below them.
    fn place_beside_a_neighbour(&self, deleted: &Deleted, position: usize) -> Option<Beside> {
        if LEADING_KINDS.contains(&self.nodes[position].kind.as_str()) {
            return None;
        }
        let (first, last) = deleted.lines;
        let siblings = || {
            iter::zip(&self.nodes, &self.parents)
                .filter(|(_, parent)| **parent == self.parents[position])
                .map(|(line, _)| line)
        };
        let above = siblings().rfind(|line| line.lines.1 < first);
        let below = siblings().find(|line| line.lines.0 > last);
        above
            .map(|line| Beside::After(held(line.id)))
            .or_else(|| below.map(|line| Beside::Before(held(line.id))))
    }
}

/// The position of the parent of each node of a Rust text, in the workspace's order: the file, and
/// then the grammar's named nodes in pre-order.
fn parents_in(text: &str) -> Vec<Option<usize>> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(text, None).unwrap();
    let mut parents = vec![None];
    add_parents(tree.root_node(), 0, &mut parents);
    parents
}

fn add_parents(node: tree_sitter::Node<'_>, parent: usize, parents: &mut Vec<Option<usize>>) {
    let position = parents.len();
    parents.push(Some(parent));
    for child in node.named_children(&mut node.walk()) {
        add_parents(child, position, parents);
    }
}

/// No blank line stands beside another, at the start or end of the text, or at the start or end of
/// a block.
fn assert_no_stranded_blank_line(text: &str, says: &str) {
    if text.is_empty() {
        return;
    }
    let edge = || iter::once("");
    let lines: Vec<&str> = edge()
        .chain(text.lines().map(str::trim))
        .chain(edge())
        .collect();
    for beside in lines.windows(2) {
        let opens = beside[0].is_empty() || beside[0].ends_with('{');
        let closes = beside[1].is_empty() || beside[1].starts_with('}');
        let stranded = (beside[1].is_empty() && opens) || (beside[0].is_empty() && closes);
        assert!(!stranded, "{says}: a stranded blank line in\n{text}");
    }
}

fn lines_of_code(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn every_node_of_a_real_file_deleted_and_put_back() {
    for example in [
        Example::new(CLOCK_PATH, CLOCK_A),
        Example::new(A_PATH, VERSION_A),
    ] {
        let ended: Vec<Ended> = (0..example.nodes.len())
            .map(|position| example.delete_and_put_back(position))
            .collect();

        let deleted = ended
            .iter()
            .filter(|ended| matches!(ended, Ended::Deleted(_)))
            .count();
        assert_eq!(deleted, 28, "{}", example.path);
        assert!(!ended.contains(&Ended::BrokeTheParse), "{}", example.path);
        assert!(!ended.contains(&Ended::Deleted(PutBack::Refused)));
        assert!(ended.contains(&Ended::Deleted(PutBack::Done)));
    }
}

/// A longer file of this repository, with an enum, long matches and texts over several lines.
static REFUSALS: LazyLock<Example> = LazyLock::new(|| {
    Example::new(
        "src/workspace/internals/domain/refusal.rs",
        include_str!("../src/workspace/internals/domain/refusal.rs"),
    )
});

/// The nodes of [`REFUSALS`] with nothing before them on their first line: most others share a
/// line, and would only try the same refusal again.
static STARTING_A_LINE: LazyLock<Vec<usize>> = LazyLock::new(|| {
    let lines: Vec<&str> = REFUSALS.text.lines().map(str::trim_start).collect();
    let starts_its_line = |line: &NodeLine| lines[line.lines.0 - 1].starts_with(&line.first_line);
    (0..REFUSALS.nodes.len())
        .filter(|position| starts_its_line(&REFUSALS.nodes[*position]))
        .collect()
});

/// The same cases on every run, and no file of failing ones, as in `kernel_properties`. A case that
/// deletes reads each of the file's nodes again by its id, so there are 32 and not 256.
fn config() -> Config {
    Config {
        cases: 32,
        rng_seed: RngSeed::Fixed(20_261_225),
        failure_persistence: None,
        ..Config::default()
    }
}

/// Any one node may be refused, and so may the way back, but not all of them: otherwise nothing
/// would have been checked.
#[test]
fn a_random_unit_deleted_and_put_back() {
    let put_back = Cell::new(0);

    let tried = TestRunner::new(config()).run(&any::<Index>(), |index| {
        let ended = REFUSALS.delete_and_put_back(*index.get(&STARTING_A_LINE));
        if ended == Ended::Deleted(PutBack::Done) {
            put_back.set(put_back.get() + 1);
        }
        Ok(())
    });

    tried.unwrap();
    assert!(put_back.get() > 0, "no node was deleted and put back");
}
