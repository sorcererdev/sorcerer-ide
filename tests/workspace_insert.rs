//! `insert_node` in `workspace` (§5.2 to §5.4): new code goes in on lines of its own beside a node
//! and what leads it, spaced as that node is, and the ids of the nodes around it go on working.

mod support;

use sorcerer_ide::kernel::diff::diff;
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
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
    A_PATH, AGREE_TEST, CLOCK_A, CLOCK_B, CLOCK_PATH, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, VERSION_A,
    file_changed, held,
};

/// The path of the small files the tests write out whole.
const SMALL: &str = "src/small.rs";

/// The side of a node the text goes in at, before the node is known.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Before,
    After,
}

impl Side {
    fn of(self, node: HeldNode) -> Beside {
        match self {
            Side::Before => Beside::Before(node),
            Side::After => Beside::After(node),
        }
    }
}

/// Nodes of version A of `tests/clock.rs`, by their position.
const FIRST_DOC_LINE: u32 = 2;
const FIRST_USE: u32 = 8;
const THIRD_USE: u32 = 18;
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
    side: Side,
    position: u32,
    text: &str,
) -> Result<Inserted, Refusal> {
    let node = held(id_at(workspace, path, position));
    insert(workspace, path, side.of(node), text)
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

/// The small file after `text` went in beside the node whose first line is `node`.
fn small_file_after(before: &str, side: Side, node: &str, text: &str) -> String {
    let (workspace, _disk) = workspace_with(SMALL, before);
    let position = position_of(&workspace, node);
    insert_at(&workspace, SMALL, side, position, text).unwrap();
    text_now(&workspace, SMALL)
}

/// `clock_a` with `bytes` put in at `offset`.
fn clock_a_with(offset: usize, bytes: &str) -> String {
    let (before, after) = CLOCK_A.split_at(offset);
    format!("{before}{bytes}{after}")
}

#[test]
fn steps_1_and_2_of_the_example() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let version_a = id_at(&workspace, CLOCK_PATH, 0).version;

    let inserted = insert_at(&workspace, CLOCK_PATH, Side::After, SECOND_TEST, AGREE_TEST).unwrap();

    assert_eq!(inserted.lines, (37, 43));
    assert_eq!(inserted.text, AGREE_TEST);
    let landed: Vec<(String, &str, (usize, usize))> = inserted
        .nodes
        .iter()
        .map(|line| (short_id(&line.id), line.kind.as_str(), line.lines))
        .collect();
    assert_eq!(
        landed,
        [
            (
                "185@6710f452.0010e6bb".to_string(),
                "attribute_item",
                (37, 37)
            ),
            (
                "188@6710f452.27c6dc82".to_string(),
                "function_item",
                (38, 43)
            ),
        ]
    );
    let b = all_nodes(&workspace, CLOCK_PATH);
    assert!(version_a.to_string().starts_with("f5742195"));
    assert_eq!(b[0].id.version, Text::new(CLOCK_B).version());
    let change = exact_insert(1_266, &CLOCK_B[1_266..1_542]);
    assert_eq!(
        inserted.events,
        [file_changed(CLOCK_PATH, CLOCK_A, change, 1, Author::Person)]
    );
    let b_text = text_now(&workspace, CLOCK_PATH);
    assert_eq!(b_text, CLOCK_B);
    assert_eq!(b_text.len(), 1_749);
    assert_eq!(b.len(), 258);
    assert_eq!(b[234].lines, (46, 50));
    assert_eq!(short_id(&b[234].id), "234@6710f452.88cb94e6");

    let request = CreateFileRequest {
        file: file(SYSTEM_CLOCK_PATH),
        text: SYSTEM_CLOCK.to_string(),
        author: Author::Person,
    };
    let created = create_file(&workspace, &request).unwrap();

    assert_eq!(short_id(&created.file.id), "0@6c751d0e.4671137c");
    assert_eq!(created.file.lines, (1, 16));
    assert_eq!(all_nodes(&workspace, SYSTEM_CLOCK_PATH).len(), 67);
}

#[test]
fn ids_after_an_insert() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let third_test = id_at(&workspace, CLOCK_PATH, THIRD_TEST);
    let whole_file = id_at(&workspace, CLOCK_PATH, 0);
    assert_eq!(short_id(&third_test), "188@f5742195.88cb94e6");
    insert_at(&workspace, CLOCK_PATH, Side::After, SECOND_TEST, AGREE_TEST).unwrap();

    let refused = replace(&workspace, CLOCK_PATH, held(whole_file), "fn a() {}\n");
    assert!(
        matches!(refused, Err(Refusal::NodeChanged { .. })),
        "{refused:?}"
    );

    replace(&workspace, CLOCK_PATH, held(third_test), "fn a() {}").unwrap();
    assert!(text_now(&workspace, CLOCK_PATH).ends_with("}\n\n#[test]\nfn a() {}\n"));
}

/// After the first `use` the text gets a blank line above it, as that `use` has one above: the
/// text joins the node it is put beside, spaced as that node is on its other side.
#[test]
fn where_an_insert_lands_in_the_example_file() {
    let table: [(Side, u32, &str, usize, &str); 5] = [
        (
            Side::After,
            THIRD_USE,
            "use std::fmt;",
            264,
            "use std::fmt;\n",
        ),
        (
            Side::After,
            FIRST_USE,
            "use std::fmt;",
            208,
            "\nuse std::fmt;\n",
        ),
        (
            Side::Before,
            FIRST_USE,
            "use std::fmt;",
            188,
            "use std::fmt;\n",
        ),
        (
            Side::Before,
            THIRD_TEST,
            "fn x() {}",
            1_267,
            "fn x() {}\n\n",
        ),
        (Side::After, THIRD_TEST, "fn x() {}", 1_473, "\nfn x() {}\n"),
    ];
    for (side, position, text, offset, bytes) in table {
        let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);

        insert_at(&workspace, CLOCK_PATH, side, position, text).unwrap();

        assert_eq!(
            text_now(&workspace, CLOCK_PATH),
            clock_a_with(offset, bytes),
            "{bytes:?} at {offset}"
        );
    }
}

#[test]
fn where_an_insert_lands() {
    let two = "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n";
    let between = "impl D {\n    fn a() {}\n\n    fn c() {}\n\n    #[inline]\n    fn b() {}\n}\n";
    let first = "impl D {\n    fn c() {}\n\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n";
    let last = "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n";
    let c = "fn c() {}";
    let table: [(&str, Side, &str, &str, &str); 7] = [
        (two, Side::After, "fn a() {}", c, between),
        (two, Side::Before, "fn a() {}", c, first),
        (two, Side::Before, "fn b() {}", c, between),
        (two, Side::After, "fn b() {}", c, last),
        (
            "impl D {\n    fn a() {}\n}\n",
            Side::After,
            "fn a() {}",
            c,
            "impl D {\n    fn a() {}\n    fn c() {}\n}\n",
        ),
        (
            "fn a() {}\n// why\n\nfn b() {}\n",
            Side::Before,
            "fn b() {}",
            c,
            "fn a() {}\n// why\n\nfn c() {}\n\nfn b() {}\n",
        ),
        (
            "impl D {\n\t/// Costs €4.\n\tfn a() {}\n\n\tfn b() {}\n}\n",
            Side::After,
            "fn a() {}",
            "/// Costs €5.\n\tfn c() {}",
            "impl D {\n\t/// Costs €4.\n\tfn a() {}\n\n\t/// Costs €5.\n\tfn c() {}\n\n\tfn b() {}\n}\n",
        ),
    ];
    for (before, side, node, text, after) in table {
        assert_eq!(small_file_after(before, side, node, text), after);
    }
}

/// An attribute followed by a comment, or by another attribute, on its line still leads the item
/// below, and so does one on the item's own line. Were it left behind, the text put in before
/// the item would take it over: `b` would stop being a test and `c` would be one.
#[test]
fn an_attribute_that_shares_its_line_stays_with_its_item() {
    for item in [
        "#[test] // slow\nfn b() {}\n",
        "#[inline] #[test]\nfn b() {}\n",
        "#[test] fn b() {}\n",
        "/* one\ntwo */ #[test] // slow\nfn b() {}\n",
    ] {
        let before = format!("fn a() {{}}\n\n{item}");
        assert_eq!(
            small_file_after(&before, Side::Before, "fn b() {}", "fn c() {}"),
            format!("fn a() {{}}\n\nfn c() {{}}\n\n{item}")
        );
        assert_eq!(
            small_file_after(&before, Side::After, "fn b() {}", "fn c() {}"),
            format!("fn a() {{}}\n\n{item}\nfn c() {{}}\n")
        );
    }
}

/// In a file that rustfmt has not seen, the comment above an item may be indented otherwise.
#[test]
fn an_insert_takes_the_indent_of_the_first_line_of_the_lead() {
    let before = "mod m {\n  // why\n    fn a() {}\n}\n";
    assert_eq!(
        small_file_after(before, Side::After, "fn a() {}", "fn b() {}"),
        "mod m {\n  // why\n    fn a() {}\n  fn b() {}\n}\n"
    );
}

/// A function with two doc lines and an attribute: a lead of three nodes.
const B_AND_ITS_LEAD: &str = "/// One.\n/// Two.\n#[test]\nfn b() {}\n";

/// The file `fn a() {}`, a blank line and `b` with its lead, after `fn c() {}` went in beside
/// the node of that lead whose first line is `lead`.
fn beside_the_lead_of_b(side: Side, lead: &str) -> String {
    let before = format!("fn a() {{}}\n\n{B_AND_ITS_LEAD}");
    small_file_after(&before, side, lead, "fn c() {}")
}

/// Were the text put directly below the attribute, `c` would be the test and `b` no longer one.
#[test]
fn after_an_attribute_is_after_its_item() {
    assert_eq!(
        beside_the_lead_of_b(Side::After, "#[test]"),
        "fn a() {}\n\n/// One.\n/// Two.\n#[test]\nfn b() {}\n\nfn c() {}\n"
    );
}

#[test]
fn before_an_attribute_is_before_the_whole_lead() {
    assert_eq!(
        beside_the_lead_of_b(Side::Before, "#[test]"),
        "fn a() {}\n\nfn c() {}\n\n/// One.\n/// Two.\n#[test]\nfn b() {}\n"
    );
}

#[test]
fn after_the_first_doc_line_is_after_the_item() {
    assert_eq!(
        beside_the_lead_of_b(Side::After, "/// One."),
        "fn a() {}\n\n/// One.\n/// Two.\n#[test]\nfn b() {}\n\nfn c() {}\n"
    );
}

#[test]
fn before_the_second_doc_line_is_before_the_whole_lead() {
    assert_eq!(
        beside_the_lead_of_b(Side::Before, "/// Two."),
        "fn a() {}\n\nfn c() {}\n\n/// One.\n/// Two.\n#[test]\nfn b() {}\n"
    );
}

#[test]
fn after_an_attribute_on_a_field_is_after_the_field() {
    let before = "struct S {\n    a: u8,\n\n    #[serde(default)]\n    b: u8,\n}\n";

    assert_eq!(
        small_file_after(before, Side::After, "#[serde(default)]", "c: u8,"),
        "struct S {\n    a: u8,\n\n    #[serde(default)]\n    b: u8,\n\n    c: u8,\n}\n"
    );
}

/// A comment with a blank line below it, or with nothing below it in its block, leads nothing. Nor
/// does the first of two such comments, since the second is no item.
#[test]
fn a_comment_standing_alone_is_a_place_of_its_own() {
    let above_a_blank_line = "fn a() {}\n\n// Alone.\n\nfn b() {}\n";
    let last_in_its_block = "fn a() {\n    b();\n    // Alone.\n}\n";
    let two_comments = "// Alone.\n// Two.\n\nfn b() {}\n";
    let table = [
        (
            above_a_blank_line,
            Side::After,
            "fn c() {}",
            "fn a() {}\n\n// Alone.\n\nfn c() {}\n\nfn b() {}\n",
        ),
        (
            above_a_blank_line,
            Side::Before,
            "fn c() {}",
            "fn a() {}\n\nfn c() {}\n\n// Alone.\n\nfn b() {}\n",
        ),
        (
            last_in_its_block,
            Side::After,
            "c();",
            "fn a() {\n    b();\n    // Alone.\n    c();\n}\n",
        ),
        (
            last_in_its_block,
            Side::Before,
            "c();",
            "fn a() {\n    b();\n    c();\n    // Alone.\n}\n",
        ),
        (
            two_comments,
            Side::After,
            "fn c() {}",
            "// Alone.\nfn c() {}\n// Two.\n\nfn b() {}\n",
        ),
    ];
    for (before, side, text, after) in table {
        assert_eq!(small_file_after(before, side, "// Alone.", text), after);
    }
}

/// The comment above `let b` leads it, and the one after it belongs to it, so the unit is two
/// lines.
#[test]
fn a_lead_stands_for_its_node_with_the_comment_after_it() {
    let before = "fn a() {\n    // About b.\n    let b = 2; // why\n}\n";

    assert_eq!(
        small_file_after(before, Side::Before, "// About b.", "let c = 3;"),
        "fn a() {\n    let c = 3;\n    // About b.\n    let b = 2; // why\n}\n"
    );
    assert_eq!(
        small_file_after(before, Side::After, "// About b.", "let c = 3;"),
        "fn a() {\n    // About b.\n    let b = 2; // why\n    let c = 3;\n}\n"
    );
}

const FIELD_WITH_COMMENT: &str = "struct S {\n    a: u8, // why\n    b: u8,\n}\n";
const LET_WITH_COMMENT: &str = "fn a() {\n    let w = 0;\n\n    let x = 1; // why\n}\n";

#[test]
fn a_comment_after_a_node_goes_with_it() {
    let table = [
        (
            FIELD_WITH_COMMENT,
            Side::After,
            "a: u8",
            "c: u8,",
            "struct S {\n    a: u8, // why\n    c: u8,\n    b: u8,\n}\n",
        ),
        (
            LET_WITH_COMMENT,
            Side::Before,
            "let x = 1;",
            "let v = 5;",
            "fn a() {\n    let w = 0;\n\n    let v = 5;\n\n    let x = 1; // why\n}\n",
        ),
        (
            LET_WITH_COMMENT,
            Side::After,
            "let x = 1;",
            "let v = 5;",
            "fn a() {\n    let w = 0;\n\n    let x = 1; // why\n\n    let v = 5;\n}\n",
        ),
    ];
    for (before, side, node, text, after) in table {
        assert_eq!(small_file_after(before, side, node, text), after);
    }
}

/// A block comment that runs on to the next line is more than one line, so it is not taken.
#[test]
fn a_comment_that_runs_on_shares_the_line() {
    let (workspace, _disk) = workspace_with(
        SMALL,
        "struct S {\n    a: u8, /* one\n    two */\n    b: u8,\n}\n",
    );
    let a = position_of(&workspace, "a: u8");

    let refused = insert_at(&workspace, SMALL, Side::After, a, "c: u8,");

    assert!(
        matches!(refused, Err(Refusal::SharesALine { .. })),
        "{refused:?}"
    );
}

#[test]
fn the_comment_after_a_node_is_not_a_place() {
    let (workspace, _disk) = workspace_with(SMALL, FIELD_WITH_COMMENT);
    let comment = position_of(&workspace, "// why");
    let fields = all_nodes(&workspace, SMALL)
        .into_iter()
        .find(|line| line.kind == "field_declaration_list")
        .unwrap();

    for side in [Side::Before, Side::After] {
        let refused = insert_at(&workspace, SMALL, side, comment, "c: u8,");

        assert_eq!(refused, Err(Refusal::SharesALine { around: fields.id }));
    }
}

/// A doc comment after a node applies to the next item, as an attribute does, so it does not
/// trail: `c: u8,` put after `a` would take `b`'s doc over.
#[test]
fn a_doc_comment_after_a_node_shares_its_line() {
    for comment in [
        "/// about b",
        "/** about b */",
        "//! about b",
        "/*! about b */",
    ] {
        let (workspace, _disk) = workspace_with(
            SMALL,
            &format!("struct S {{\n    a: u8, {comment}\n    b: u8,\n}}\n"),
        );
        let a = position_of(&workspace, "a: u8");

        let refused = insert_at(&workspace, SMALL, Side::After, a, "c: u8,");

        assert!(
            matches!(refused, Err(Refusal::SharesALine { .. })),
            "{comment}: {refused:?}"
        );
    }
}

/// The node `a\n.b()` stands inside the statement that starts at the same byte, so its
/// neighbours are the nodes beside the statement's own parent: the chain gets no blank line.
#[test]
fn a_node_inside_a_chain_has_no_neighbour_there() {
    let before = "fn f() {\n    let a = 1;\n\n    a\n        .b()\n        .c();\n}\n";
    let (workspace, _disk) = workspace_with(SMALL, before);
    let inner = all_nodes(&workspace, SMALL)
        .into_iter()
        .find(|line| {
            line.first_line == "a"
                && line.kind == "call_expression"
                && line.lines.1 == line.lines.0 + 1
        })
        .unwrap();

    insert_at(&workspace, SMALL, Side::After, inner.id.position, ".x()").unwrap();

    assert_eq!(
        text_now(&workspace, SMALL),
        "fn f() {\n    let a = 1;\n\n    a\n        .b()\n    .x()\n        .c();\n}\n"
    );
}

/// The `if_expression` is all of its `expression_statement`, which the attribute leads. Put
/// directly above the `if`, `h();` would take the attribute over.
#[test]
fn before_a_node_that_is_all_of_its_parent_is_before_its_parent() {
    let before = "fn f() {\n    #[cfg(x)]\n    if a {\n    }\n    g();\n}\n";
    let (workspace, _disk) = workspace_with(SMALL, before);
    let the_if = all_nodes(&workspace, SMALL)
        .into_iter()
        .find(|line| line.kind == "if_expression")
        .unwrap();

    insert_at(&workspace, SMALL, Side::Before, the_if.id.position, "h();").unwrap();

    assert_eq!(
        text_now(&workspace, SMALL),
        "fn f() {\n    h();\n    #[cfg(x)]\n    if a {\n    }\n    g();\n}\n"
    );
}

#[test]
fn a_variant_goes_in_with_its_comma() {
    let after = small_file_after(
        "enum E {\n    /// One.\n    A,\n    B,\n}\n",
        Side::After,
        "B",
        "/// Three.\n    C { x: u8 },",
    );

    assert_eq!(
        after,
        "enum E {\n    /// One.\n    A,\n    B,\n    /// Three.\n    C { x: u8 },\n}\n"
    );
}

#[test]
fn a_comment_after_code_leads_nothing() {
    let before = "fn a() {\n    let x = 1; // why\n    let y = 2;\n}\n";

    assert_eq!(
        small_file_after(before, Side::Before, "let y = 2;", "let z = 3;"),
        "fn a() {\n    let x = 1; // why\n    let z = 3;\n    let y = 2;\n}\n"
    );

    let two_comments = "fn a() {\n    let x = 1; /* b */ // c\n    let y = 2;\n}\n";
    assert_eq!(
        small_file_after(two_comments, Side::Before, "let y = 2;", "let z = 3;"),
        "fn a() {\n    let x = 1; /* b */ // c\n    let z = 3;\n    let y = 2;\n}\n"
    );

    let (workspace, _disk) = workspace_with(SMALL, two_comments);
    let let_x = position_of(&workspace, "let x = 1;");
    let refused = insert_at(&workspace, SMALL, Side::After, let_x, "let z = 3;");
    assert!(
        matches!(refused, Err(Refusal::SharesALine { .. })),
        "{refused:?}"
    );
}

#[test]
fn an_inner_doc_comment_is_not_a_lead() {
    let after = small_file_after(
        "//! Doc.\nuse a::b;\n",
        Side::Before,
        "use a::b;",
        "use c::d;",
    );

    assert_eq!(after, "//! Doc.\nuse c::d;\nuse a::b;\n");
}

/// The Rust grammar counts the line end as part of a doc comment, so the text must go in after
/// it: put in before it, it would change the comment.
#[test]
fn after_a_doc_comment_keeps_its_id() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let doc_line = id_at(&workspace, CLOCK_PATH, FIRST_DOC_LINE);

    insert(
        &workspace,
        CLOCK_PATH,
        Beside::After(held(doc_line)),
        "fn x() {}",
    )
    .unwrap();

    let now = read(&workspace, CLOCK_PATH, held(doc_line)).unwrap();
    assert_eq!(now.id.position, FIRST_DOC_LINE);
    assert_eq!(now.id.hash, doc_line.hash);
}

#[test]
fn a_node_that_shares_its_line() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let around = id_at(&workspace, CLOCK_PATH, 59);

    for side in [Side::Before, Side::After] {
        let refused = insert_at(&workspace, CLOCK_PATH, side, 61, "fn x() {}").unwrap_err();

        assert_eq!(refused, Refusal::SharesALine { around });
        assert_eq!(
            refused.text(),
            "the node shares its line with other code. Replace the node around it, \
             59@f5742195.64daec3f, instead."
        );
    }
}

#[test]
fn nothing_beside_the_root() {
    let table = [
        (CLOCK_PATH, CLOCK_A, 0),
        (CLOCK_PATH, CLOCK_A, 1),
        ("notes.txt", "one\ntwo\n", 0),
        (SMALL, "fn x( {", 0),
    ];
    for (path, text, position) in table {
        for side in [Side::Before, Side::After] {
            let (workspace, _disk) = workspace_with(path, text);

            let refused = insert_at(&workspace, path, side, position, "fn x() {}").unwrap_err();

            assert_eq!(refused, Refusal::NothingBesideTheRoot);
            assert_eq!(
                refused.text(),
                "nothing can be put beside a file's root, or deleted in its place. Give a node \
                 inside it; to change the whole file, replace the file's own node; to delete the \
                 file, use `delete-file`."
            );
        }
    }
}

/// The second test with another body, as a replace of its block or of the whole function leaves it.
const SECOND_TEST_REWRITTEN: &str =
    "fn a_clock_can_be_shared_between_threads() {\n    assert!(true);\n}";

/// `clock_a` with the second test rewritten and `fn x() {}` put in after it.
fn clock_a_rewritten_with_x() -> String {
    let start = CLOCK_A
        .find("fn a_clock_can_be_shared_between_threads")
        .unwrap();
    let (before, after) = (&CLOCK_A[..start], &CLOCK_A[1_266..]);
    format!("{before}{SECOND_TEST_REWRITTEN}\n\nfn x() {{}}\n{after}")
}

#[test]
fn a_changed_node_is_still_a_place() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let version_a = all_nodes(&workspace, CLOCK_PATH);
    let second_test = version_a[SECOND_TEST as usize].id;
    let its_block = version_a
        .iter()
        .skip(SECOND_TEST as usize)
        .find(|line| line.kind == "block")
        .unwrap();
    let other_body = "{\n    assert!(true);\n}";
    replace(&workspace, CLOCK_PATH, held(its_block.id), other_body).unwrap();
    let changed = read(&workspace, CLOCK_PATH, held(second_test)).unwrap();
    assert_eq!(changed.text, SECOND_TEST_REWRITTEN);
    assert_ne!(changed.id.hash, second_test.hash);

    let after_it = Beside::After(held(second_test));
    insert(&workspace, CLOCK_PATH, after_it, "fn x() {}").unwrap();

    assert_eq!(text_now(&workspace, CLOCK_PATH), clock_a_rewritten_with_x());
}

/// A replace of a whole node is diffed over all of it, so its old id leads to the new node only
/// by a guess. The id the replace gives back is the one to go on with.
#[test]
fn a_node_replaced_whole_is_read_again() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let second_test = held(id_at(&workspace, CLOCK_PATH, SECOND_TEST));
    let replaced = replace(
        &workspace,
        CLOCK_PATH,
        second_test.clone(),
        SECOND_TEST_REWRITTEN,
    )
    .unwrap();

    let after_the_old_id = Beside::After(second_test);
    assert_eq!(
        insert(&workspace, CLOCK_PATH, after_the_old_id, "fn x() {}"),
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );

    let after_the_new_id = Beside::After(held(replaced.node.unwrap().id));
    insert(&workspace, CLOCK_PATH, after_the_new_id, "fn x() {}").unwrap();
    assert_eq!(text_now(&workspace, CLOCK_PATH), clock_a_rewritten_with_x());
}

#[test]
fn a_node_gone_or_guessed_is_refused() {
    let (gone, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let second_test = held(id_at(&gone, CLOCK_PATH, SECOND_TEST));
    let two_functions = "fn one() {}\n\nfn two() {}";
    replace(&gone, CLOCK_PATH, second_test.clone(), two_functions).unwrap();
    assert_eq!(
        insert(&gone, CLOCK_PATH, Beside::After(second_test), "fn x() {}"),
        Err(Refusal::NodeGone)
    );

    let (guessed, disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let second_test = held(id_at(&guessed, CLOCK_PATH, SECOND_TEST));
    insert_at(&guessed, CLOCK_PATH, Side::After, SECOND_TEST, AGREE_TEST).unwrap();
    save(&guessed);
    disk.write(CLOCK_PATH, &format!("{CLOCK_B}\nfn at_the_end() {{}}\n"));
    assert_eq!(
        insert(
            &guessed,
            CLOCK_PATH,
            Beside::After(second_test),
            "fn x() {}"
        ),
        Err(Refusal::ReadAgain(ReadAgain::ChangedOutside))
    );
}

#[test]
fn text_that_is_refused() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);
    let version_a = id_at(&workspace, CLOCK_PATH, 0).version;

    for (text, refusal) in [
        (" \n ", Refusal::EmptyText),
        ("fn (", Refusal::BreaksTheParse),
    ] {
        let refused = insert_at(&workspace, CLOCK_PATH, Side::After, SECOND_TEST, text);

        assert_eq!(refused, Err(refusal));
        assert_eq!(text_now(&workspace, CLOCK_PATH), CLOCK_A);
        assert_eq!(id_at(&workspace, CLOCK_PATH, 0).version, version_a);
        assert_eq!(unsaved_files(&workspace), Ok(vec![]));
    }
}

/// The place is looked at before the text, so an agent with both wrong hears of the place first.
#[test]
fn a_shared_line_is_refused_before_an_empty_text() {
    let (workspace, _disk) = workspace_with(CLOCK_PATH, CLOCK_A);

    let refused = insert_at(&workspace, CLOCK_PATH, Side::After, 61, "");

    assert!(
        matches!(refused, Err(Refusal::SharesALine { .. })),
        "{refused:?}"
    );
}

#[test]
fn white_space_at_the_ends_is_dropped() {
    let before = "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n";

    let with_spaces = "\n\n      fn c() {}\n\n";

    assert_eq!(
        small_file_after(before, Side::After, "fn a() {}", with_spaces),
        small_file_after(before, Side::After, "fn a() {}", "fn c() {}")
    );
}

#[test]
fn the_reply_shows_the_text_as_it_landed() {
    let (workspace, _disk) = workspace_with(
        SMALL,
        "impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n",
    );
    let a = position_of(&workspace, "fn a() {}");

    let inserted = insert_at(&workspace, SMALL, Side::After, a, "fn c() {\n    1\n}").unwrap();

    assert_eq!(inserted.text, "    fn c() {\n    1\n}");
    assert_eq!(inserted.lines, (4, 6));
}

#[test]
fn after_the_last_node_of_a_file_with_no_final_line_end() {
    let (workspace, _disk) = workspace_with(SMALL, "fn a() {}\n\nfn b() {}");
    let b = position_of(&workspace, "fn b() {}");

    let inserted = insert_at(&workspace, SMALL, Side::After, b, "fn c() {}").unwrap();

    assert_eq!(
        text_now(&workspace, SMALL),
        "fn a() {}\n\nfn b() {}\n\nfn c() {}"
    );
    assert_eq!(inserted.lines, (5, 5));
}

#[test]
fn a_file_with_crlf_gets_crlf() {
    let before = "fn a() {}\r\n\r\nfn b() {}\r\n";

    assert_eq!(
        small_file_after(before, Side::After, "fn b() {}", "fn c() {}"),
        "fn a() {}\r\n\r\nfn b() {}\r\n\r\nfn c() {}\r\n"
    );
    assert_eq!(
        small_file_after(before.trim_end(), Side::After, "fn b() {}", "fn c() {}"),
        "fn a() {}\r\n\r\nfn b() {}\r\n\r\nfn c() {}"
    );
}

#[test]
fn a_disk_change_comes_first_in_the_events() {
    let (workspace, disk) = workspace_with(SMALL, "fn a() {}\n");
    let a = position_of(&workspace, "fn a() {}");
    insert_at(&workspace, SMALL, Side::After, a, "fn b() {}").unwrap();
    save(&workspace);
    let saved = text_now(&workspace, SMALL);
    let from_the_disk = "fn a() {}\nfn other() {}\n";
    disk.write(SMALL, from_the_disk);

    let inserted = insert_at(&workspace, SMALL, Side::After, a, "fn c() {}").unwrap();

    let after = text_now(&workspace, SMALL);
    let landed = &after[10..after.len() - "fn other() {}\n".len()];
    assert_eq!(landed.trim(), "fn c() {}");
    let by_the_disk = diff(&Text::new(&saved), &Text::new(from_the_disk));
    assert_eq!(
        inserted.events,
        [
            file_changed(SMALL, &saved, by_the_disk, 2, Author::Disk),
            file_changed(
                SMALL,
                from_the_disk,
                exact_insert(10, landed),
                3,
                Author::Person
            ),
        ]
    );
}

/// The change that puts `text` in at byte `at`, and nothing else.
fn exact_insert(at: usize, text: &str) -> Change {
    let edit = Edit::Exact {
        range: at..at,
        text: text.to_string(),
    };
    Change { edits: vec![edit] }
}

/// `text` without the lines `lines` and without `blank` lines beside them, which must be blank:
/// above them for an insert after a node, below them for one before it.
fn without_the_insert(text: &str, lines: (usize, usize), blank: usize, side: Side) -> String {
    let beside = match side {
        Side::Before => lines.1 + 1..lines.1 + 1 + blank,
        Side::After => lines.0 - blank..lines.0,
    };
    let numbered = || (1..).zip(text.split_inclusive('\n'));
    for (number, line) in numbered().filter(|(number, _)| beside.contains(number)) {
        assert_eq!(line.trim(), "", "line {number} was put in and is not blank");
    }
    numbered()
        .filter(|(number, _)| !beside.contains(number) && !(lines.0..=lines.1).contains(number))
        .map(|(_, line)| line)
        .collect()
}

/// Puts a marker beside `node`, as listed in `text`, in a fresh workspace. True when it went in, after
/// checking that nothing else changed and that the node's first id still reads as the same node;
/// false when it was refused for its place.
fn marker_goes_in_beside(path: &str, text: &str, side: Side, node: NodeId) -> bool {
    let (workspace, _disk) = workspace_with(path, text);
    let position = node.position;
    let inserted = match insert(&workspace, path, side.of(held(node)), "// marker") {
        Ok(inserted) => inserted,
        Err(Refusal::SharesALine { .. } | Refusal::NothingBesideTheRoot) => return false,
        Err(refusal) => panic!("beside {position} of {path}: {refusal:?}"),
    };

    let after = text_now(&workspace, path);
    let lines_put_in = after.lines().count() - text.lines().count();
    let blank = lines_put_in - 1;
    let marker = after.lines().nth(inserted.lines.0 - 1).unwrap();
    assert_eq!(marker, inserted.text, "beside {position} of {path}");
    assert_eq!(marker.trim(), "// marker");
    assert_eq!(
        without_the_insert(&after, inserted.lines, blank, side),
        text,
        "beside {position} of {path}"
    );
    let now = read(&workspace, path, held(node)).unwrap();
    assert_eq!(now.id.hash, node.hash, "beside {position} of {path}");
    true
}

/// How many inserts of a marker went in, over every node of the file and both sides, and how
/// many were refused.
fn beside_every_node_of(path: &str, text: &str) -> (usize, usize) {
    let (workspace, _disk) = workspace_with(path, text);
    let went_in: Vec<bool> = all_nodes(&workspace, path)
        .into_iter()
        .flat_map(|line| {
            [Side::Before, Side::After].map(|side| marker_goes_in_beside(path, text, side, line.id))
        })
        .collect();
    let accepted = went_in.iter().filter(|went_in| **went_in).count();
    (accepted, went_in.len() - accepted)
}

#[test]
fn beside_every_node_of_a_real_file() {
    let clock = beside_every_node_of(CLOCK_PATH, CLOCK_A);
    let fixed_clock = beside_every_node_of(A_PATH, VERSION_A);

    assert!(
        clock.0 >= 40,
        "(accepted, refused): clock_a {clock:?}, version A {fixed_clock:?}"
    );
    assert_eq!(clock.0 + clock.1, 2 * 212);
    assert_eq!(fixed_clock.0 + fixed_clock.1, 2 * 116);
}
