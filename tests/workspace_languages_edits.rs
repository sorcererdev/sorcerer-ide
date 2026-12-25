//! Edits in TOML, YAML, Markdown and JSON files: the rules about lines (§5.2 to §5.5) hold for
//! them as they do for Rust.

mod support;

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, Deleted, delete_node};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, Inserted, insert_node};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::{
    Author, Beside, FilePath, HeldNode, NewText, NodeLine, NodeNow, Refusal,
};
use support::{files_of_the_four_languages, held, path_in_the_repository};

const TOML: &str = "a.toml";
const YAML: &str = "a.yaml";
const MARKDOWN: &str = "a.md";
const JSON: &str = "a.json";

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

/// The one node of a kind that starts with a line: `("pair", "x = 1")`.
type Named<'a> = (&'a str, &'a str);

fn node_named(workspace: &Workspace, path: &str, (kind, first_line): Named) -> HeldNode {
    let all = all_nodes(workspace, path);
    let is_it = |node: &&NodeLine| node.kind == kind && node.first_line == first_line;
    let found: Vec<&NodeLine> = all.iter().filter(is_it).collect();
    assert_eq!(found.len(), 1, "{kind} {first_line:?} in {all:#?}");
    held(found[0].id)
}

fn read(workspace: &Workspace, path: &str, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(path),
        node,
    };
    read_node(workspace, &request)
}

fn text_now(workspace: &Workspace, path: &str) -> String {
    let whole = held(all_nodes(workspace, path)[0].id);
    read(workspace, path, whole).unwrap().text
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

fn delete(workspace: &Workspace, path: &str, node: HeldNode) -> Result<Deleted, Refusal> {
    let request = DeleteNodeRequest {
        file: file(path),
        node,
        author: Author::Person,
    };
    delete_node(workspace, &request)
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

/// What a file that holds `before` holds once `new` is put after the node named.
fn with_after(path: &str, before: &str, node: Named, new: &str) -> Result<String, Refusal> {
    with_beside(path, before, node, Beside::After, new)
}

/// What a file that holds `before` holds once `new` is put before the node named.
fn with_before(path: &str, before: &str, node: Named, new: &str) -> Result<String, Refusal> {
    with_beside(path, before, node, Beside::Before, new)
}

/// The same for either side. The reply must show the lines that are then in the file.
fn with_beside(
    path: &str,
    before: &str,
    node: Named,
    side: fn(HeldNode) -> Beside,
    new: &str,
) -> Result<String, Refusal> {
    let (workspace, _disk) = workspace_with(path, before);
    let node = node_named(&workspace, path, node);
    let inserted = insert(&workspace, path, side(node), new)?;
    let after = text_now(&workspace, path);
    let (first, last) = inserted.lines;
    let landed: Vec<&str> = after
        .lines()
        .skip(first - 1)
        .take(last + 1 - first)
        .collect();
    assert_eq!(landed.join("\n"), inserted.text.replace('\r', ""));
    Ok(after)
}

/// What a file that holds `before` holds once the node named is deleted.
fn without(path: &str, before: &str, node: Named) -> Result<String, Refusal> {
    let (workspace, _disk) = workspace_with(path, before);
    let node = node_named(&workspace, path, node);
    delete(&workspace, path, node)?;
    Ok(text_now(&workspace, path))
}

/// What a file that holds `before` holds once the node named is replaced by `new`.
fn with_replaced(path: &str, before: &str, node: Named, new: &str) -> Result<String, Refusal> {
    let (workspace, _disk) = workspace_with(path, before);
    let node = node_named(&workspace, path, node);
    replace(&workspace, path, node, new)?;
    Ok(text_now(&workspace, path))
}

fn text(text: &str) -> Result<String, Refusal> {
    Ok(text.to_string())
}

fn assert_shares_a_line<T: std::fmt::Debug>(outcome: Result<T, Refusal>) {
    assert!(
        matches!(outcome, Err(Refusal::SharesALine { .. })),
        "{outcome:?}"
    );
}

// --- Markdown ---

#[test]
fn a_paragraph_beside_one_with_no_blank_line_gets_one() {
    let tight = "# T\npara\n\n## S\n";
    let para = ("paragraph", "para");

    assert_eq!(
        with_after(MARKDOWN, tight, para, "new"),
        text("# T\npara\n\nnew\n\n## S\n")
    );
    assert_eq!(
        with_before(MARKDOWN, tight, para, "new"),
        text("# T\n\nnew\n\npara\n\n## S\n")
    );
}

/// Without the blank line below it, the new paragraph would take `para` in.
#[test]
fn a_paragraph_put_between_two_blocks_gets_a_blank_line_on_each_side() {
    let heading = ("atx_heading", "# T");
    assert_eq!(
        with_after(MARKDOWN, "# T\npara\n", heading, "new"),
        text("# T\n\nnew\n\npara\n")
    );
    for heading in [("section", "# S"), ("atx_heading", "# S")] {
        assert_eq!(
            with_before(MARKDOWN, "para\n# S\nmore\n", heading, "new"),
            text("para\n\nnew\n\n# S\nmore\n")
        );
    }
    assert_eq!(
        with_before(MARKDOWN, "\npara\n", ("paragraph", "para"), "new"),
        text("\nnew\n\npara\n")
    );
}

#[test]
fn a_section_after_a_section_keeps_one_blank_line_on_each_side() {
    let before = "# A\n\nx\n\n# B\n\ny\n";

    assert_eq!(
        with_after(MARKDOWN, before, ("section", "# A"), "# N\n\nn\n"),
        text("# A\n\nx\n\n# N\n\nn\n\n# B\n\ny\n")
    );
    assert_eq!(
        with_after(MARKDOWN, before, ("section", "# B"), "# N\n\nn\n"),
        text("# A\n\nx\n\n# B\n\ny\n\n# N\n\nn\n")
    );
}

#[test]
fn the_last_section_deleted_leaves_no_blank_line_at_the_end() {
    assert_eq!(
        without(MARKDOWN, "# A\n\nx\n\n## B\n\ny\n", ("section", "## B")),
        text("# A\n\nx\n")
    );
}

const TABLE: &str = "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\nend\n";

#[test]
fn a_row_joins_its_table() {
    let last = ("pipe_table_row", "| 3 | 4 |");
    assert_eq!(
        with_after(MARKDOWN, TABLE, last, "| 5 | 6 |"),
        text("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n\nend\n")
    );
    let line_below_the_header = ("pipe_table_delimiter_row", "|---|---|");
    assert_eq!(
        with_after(MARKDOWN, TABLE, line_below_the_header, "| 5 | 6 |"),
        text("| a | b |\n|---|---|\n| 5 | 6 |\n| 1 | 2 |\n| 3 | 4 |\n\nend\n")
    );
}

/// A row of one cell with no `|` is all of its cell.
#[test]
fn a_row_joins_a_table_of_one_cell() {
    let before = "| a |\n|---|\none\ntwo\n";
    assert_eq!(
        with_after(MARKDOWN, before, ("pipe_table_cell", "one"), "new"),
        text("| a |\n|---|\none\nnew\ntwo\n")
    );
}

#[test]
fn an_item_joins_its_list() {
    let nested = "- one\n  - in\n  - in2\n- two\n";
    assert_eq!(
        with_after(MARKDOWN, nested, ("list_item", "- in2"), "- new"),
        text("- one\n  - in\n  - in2\n  - new\n- two\n")
    );
    assert_eq!(
        with_before(MARKDOWN, nested, ("list_item", "- two"), "- new"),
        text("- one\n  - in\n  - in2\n- new\n- two\n")
    );
}

/// An only item is all of its list, and the edit is beside the list; but the author named an item.
#[test]
fn an_item_joins_a_list_of_one() {
    let before = "- one\n  - in\n- two\n";
    assert_eq!(
        with_after(MARKDOWN, before, ("list_item", "- in"), "- new"),
        text("- one\n  - in\n  - new\n- two\n")
    );
    assert_eq!(
        with_after(MARKDOWN, before, ("list", "- in"), "new"),
        text("- one\n  - in\n\n  new\n\n- two\n")
    );
}

#[test]
fn a_paragraph_in_a_block_quote_shares_its_line() {
    let before = "> q1\n>\n> q2\n";
    let quoted = ("paragraph", "q2");

    assert_shares_a_line(with_after(MARKDOWN, before, quoted, "new"));
    assert_shares_a_line(without(MARKDOWN, before, quoted));
    assert_eq!(
        with_replaced(MARKDOWN, before, ("paragraph", "q1"), "new"),
        text("> new\n>\n> q2\n")
    );
}

#[test]
fn the_second_paragraph_of_an_item_goes_with_its_indent() {
    let before = "- one\n\n  more\n\n- two\n";
    let second = ("paragraph", "more");

    assert_eq!(without(MARKDOWN, before, second), text("- one\n\n- two\n"));
    assert_eq!(
        with_after(MARKDOWN, before, second, "new"),
        text("- one\n\n  more\n\n  new\n\n- two\n")
    );
}

#[test]
fn a_section_replaced_leaves_the_next_heading_as_it_was() {
    assert_eq!(
        with_replaced(
            MARKDOWN,
            "# A\n\nx\n\n# B\n\ny\n",
            ("section", "# A"),
            "# N\n\nx"
        ),
        text("# N\n\nx\n\n# B\n\ny\n")
    );
}

// --- TOML ---

#[test]
fn a_dependency_after_another_joins_it() {
    let before = "[package]\nname = \"a\"\n\n[dependencies]\nclap = \"4\" # why\nserde = \"1\"\n";

    assert_eq!(
        with_after(TOML, before, ("pair", "serde = \"1\""), "tempfile = \"3\""),
        text(&format!("{before}tempfile = \"3\"\n"))
    );
}

const TWO_TABLES: &str = "[a] # head\nx = 1 # why\n\n# about b\n# more b\n[b]\ny = 2\n";

#[test]
fn a_toml_table_goes_with_the_comments_above_it() {
    assert_eq!(
        without(TOML, TWO_TABLES, ("table", "[a] # head")),
        text("# about b\n# more b\n[b]\ny = 2\n")
    );
    assert_eq!(
        without(TOML, TWO_TABLES, ("table", "[b]")),
        text("[a] # head\nx = 1 # why\n")
    );
}

#[test]
fn a_toml_pair_goes_with_the_comment_after_it() {
    let before = "[a]\nw = 0\nx = 1 # why\n# about y\ny = 2\n";

    assert_eq!(
        without(TOML, before, ("pair", "x = 1 # why")),
        text("[a]\nw = 0\n# about y\ny = 2\n")
    );
}

// --- YAML ---

const NESTED_MAPPINGS: &str = "b:\n  # first\n  c: 1\n  d:\n    e: 2 # deep\n# about f\nf: 3\n";

#[test]
fn a_step_after_a_step() {
    let before = "steps:\n  - uses: a\n    with: 1\n\n  # about b\n  - run: b\n";

    assert_eq!(
        with_after(
            YAML,
            before,
            ("block_sequence_item", "- run: b"),
            "- run: c\n    if: d"
        ),
        text(&format!("{before}\n  - run: c\n    if: d\n"))
    );
}

#[test]
fn a_yaml_pair_goes_with_the_comments_above_it() {
    let pair = "block_mapping_pair";

    assert_eq!(
        without(YAML, NESTED_MAPPINGS, (pair, "c: 1")),
        text("b:\n  d:\n    e: 2 # deep\n# about f\nf: 3\n")
    );
    assert_eq!(
        without(YAML, NESTED_MAPPINGS, (pair, "f: 3")),
        text("b:\n  # first\n  c: 1\n  d:\n    e: 2 # deep\n")
    );
    assert_eq!(
        without(YAML, NESTED_MAPPINGS, (pair, "b:")),
        text("# about f\nf: 3\n")
    );
}

#[test]
fn a_block_scalar_replaced_leaves_the_next_pair_on_its_own_line() {
    assert_eq!(
        with_replaced(
            YAML,
            "run: |\n  a\n  b\nnext: 1\n",
            ("block_scalar", "|"),
            "|\n  c"
        ),
        text("run: |\n  c\nnext: 1\n")
    );
}

/// The comment leads `- c`, though it is indented more. Indented as the comment is, `- new` would be
/// more of the word `b`.
#[test]
fn an_item_is_indented_as_the_item_it_is_put_beside() {
    let before = "a:\n  - b\n    # odd\n  - c\n";
    let item = ("block_sequence_item", "- c");

    assert_eq!(
        with_before(YAML, before, item, "- new"),
        text("a:\n  - b\n  - new\n    # odd\n  - c\n")
    );
    assert_eq!(
        with_after(YAML, before, item, "- new"),
        text("a:\n  - b\n    # odd\n  - c\n  - new\n")
    );
}

/// After `|+` the blank lines below the text are part of the value, so an edit of a node beside it
/// would change the value unseen. Such a file has one node, and is replaced as a whole.
#[test]
fn a_block_scalar_that_keeps_its_blank_lines_stands_alone() {
    for kept in ["|+", ">+", "|2+ # why", "|+2"] {
        let before = format!("run: {kept}\n  a\n\nnext: 1\n");
        let (workspace, _disk) = workspace_with(YAML, &before);
        assert_eq!(all_nodes(&workspace, YAML).len(), 1, "{kept}");
    }

    let no_blank_line = "a: 1\n\nrun: |+\n  a\nnext: 1\n";
    assert_eq!(
        without(YAML, no_blank_line, ("block_mapping_pair", "next: 1")),
        text("a: 1\n\nrun: |+\n  a\n")
    );
    assert_eq!(
        with_after(
            YAML,
            no_blank_line,
            ("block_mapping_pair", "run: |+"),
            "n: 0"
        ),
        Err(Refusal::BreaksTheParse)
    );
    let dropped = "run: |\n  a + b\n\nnext: 1\n";
    assert_eq!(
        without(YAML, dropped, ("block_mapping_pair", "next: 1")),
        text("run: |\n  a + b\n")
    );
}

// --- JSON ---

const MEMBERS: &str = "{\n  \"a\": 1,\n  \"b\": 2\n}\n";

#[test]
fn a_json_member_is_put_in_with_its_comma() {
    assert_eq!(
        with_after(JSON, MEMBERS, ("pair", "\"a\": 1"), "\"n\": 0,"),
        text("{\n  \"a\": 1,\n  \"n\": 0,\n  \"b\": 2\n}\n")
    );
    assert_eq!(
        with_after(JSON, MEMBERS, ("pair", "\"b\": 2"), "\"n\": 0"),
        Err(Refusal::BreaksTheParse)
    );
}

#[test]
fn a_json_member_goes_with_its_comma() {
    assert_eq!(
        without(JSON, MEMBERS, ("pair", "\"a\": 1")),
        text("{\n  \"b\": 2\n}\n")
    );
    assert_eq!(
        without(JSON, MEMBERS, ("pair", "\"b\": 2")),
        Err(Refusal::BreaksTheParse)
    );
}

#[test]
fn a_node_of_a_json_file_of_one_line_shares_it() {
    let one_line = "{ \"a\": 1 }\n";
    let pair = ("pair", "\"a\": 1");

    assert_shares_a_line(without(JSON, one_line, pair));
    assert_shares_a_line(with_after(JSON, one_line, pair, "\"b\": 2"));
}

// --- every language ---

#[test]
fn a_file_with_crlf_keeps_it() {
    let paragraph = ("paragraph", "para");
    let markdown = "# T\npara\n\n## S\n";
    let cases = [
        (MARKDOWN, markdown, paragraph, "new"),
        (TOML, TWO_TABLES, ("table", "[b]"), "[n]"),
        (
            YAML,
            NESTED_MAPPINGS,
            ("block_mapping_pair", "f: 3"),
            "n: 0",
        ),
        (JSON, MEMBERS, ("pair", "\"a\": 1"), "\"n\": 0,"),
    ];
    for (path, before, node, new) in cases {
        let with_crlf = before.replace('\n', "\r\n");
        let crlf_of = |after: String| after.replace('\n', "\r\n");

        assert_eq!(
            with_after(path, &with_crlf, node, new),
            with_after(path, before, node, new).map(crlf_of),
        );
        assert_eq!(
            without(path, &with_crlf, node),
            without(path, before, node).map(crlf_of),
        );
    }
}

/// A no-break space is text in YAML and Markdown, so a line of one is not blank.
#[test]
fn a_line_of_a_no_break_space_is_not_blank() {
    let markdown = "one\n\n\u{a0}\n\ntwo\n";
    assert_eq!(
        without(MARKDOWN, markdown, ("paragraph", "two")),
        text("one\n\n\u{a0}\n")
    );
    let yaml = "a:\n  \u{a0}\nb: 1\n";
    assert_eq!(
        without(YAML, yaml, ("block_mapping_pair", "b: 1")),
        text("a:\n  \u{a0}\n")
    );
    assert_eq!(
        with_after(YAML, "a: 1\n", ("block_mapping_pair", "a: 1"), "b: \u{a0}"),
        text("a: 1\nb: \u{a0}\n")
    );
}

// --- text that must stay as it is ---

/// The comment is indented as what `env` would hold, so it goes with `env`. Left behind, it would be
/// a line of the script.
#[test]
fn a_comment_below_a_key_with_no_value_goes_with_it() {
    let before = "job:\n  run: |\n    echo a\n  env: # why\n    # X: 1\n    # Y: 2\nnext: 2\n";
    assert_eq!(
        without(YAML, before, ("block_mapping_pair", "env: # why")),
        text("job:\n  run: |\n    echo a\nnext: 2\n")
    );
    assert_eq!(
        without(
            YAML,
            "- |\n  a\n-\n  # why\n- c\n",
            ("block_sequence_item", "- c")
        ),
        text("- |\n  a\n-\n  # why\n")
    );
    assert_eq!(
        without(
            YAML,
            "a: 1\nenv: !t\n  # X: 1\nb: 2\n",
            ("block_mapping_pair", "env: !t")
        ),
        text("a: 1\nb: 2\n")
    );
}

#[test]
fn an_edit_that_would_change_a_yaml_value_beside_it_is_refused() {
    let changes_one = |outcome: Result<String, Refusal>| {
        assert!(
            matches!(outcome, Err(Refusal::ChangesANodeBeside { .. })),
            "{outcome:?}"
        );
    };
    let script = "a:\n  run: |\n    echo a\n# off\n    # X: 1\nb: 1\n";
    changes_one(without(YAML, script, ("comment", "# off")));
    let note = "- a\n- b\n  # note\n\n- c\n";
    changes_one(with_before(YAML, note, ("comment", "# note"), "- n"));
}

/// Lines of white space below a block scalar are part of its value when they are indented more than
/// its text, even without a `+`.
#[test]
fn a_block_scalar_with_a_longer_line_of_spaces_below_stands_alone() {
    for before in [
        "run: |\n  a\n    \nb: 1\n",
        "run: |-\n  a\n\n  \t\nb: 1\n",
        "run: |1\n   a\n   \nb: 1\n",
    ] {
        let (workspace, _disk) = workspace_with(YAML, before);
        assert_eq!(all_nodes(&workspace, YAML).len(), 1, "{before:?}");
    }
    let spacing = "run: |\n  a\n  \nb: 1\n";
    assert_eq!(
        without(YAML, spacing, ("block_mapping_pair", "b: 1")),
        text("run: |\n  a\n")
    );
}

#[test]
fn a_line_joins_the_code_it_is_put_beside() {
    let code = "p\n```sh\na\nb\n```\nq\n";
    let content = ("code_fence_content", "a");
    assert_eq!(
        with_after(MARKDOWN, code, content, "c"),
        text("p\n```sh\na\nb\nc\n```\nq\n")
    );
    assert_eq!(
        with_before(MARKDOWN, code, content, "c"),
        text("p\n```sh\nc\na\nb\n```\nq\n")
    );
}

/// The closing fence has one mark more, so that each of the two has a first line of its own.
#[test]
fn text_beside_a_fence_is_spaced_on_its_outer_side_only() {
    let block = "p\n```\n````\nq\n";
    let opening = ("fenced_code_block_delimiter", "```");
    let closing = ("fenced_code_block_delimiter", "````");
    for inside in [
        with_after(MARKDOWN, block, opening, "c"),
        with_before(MARKDOWN, block, closing, "c"),
    ] {
        assert_eq!(inside, text("p\n```\nc\n````\nq\n"));
    }
    assert_eq!(
        with_before(MARKDOWN, block, opening, "c"),
        text("p\n\nc\n\n```\n````\nq\n")
    );
    assert_eq!(
        with_after(MARKDOWN, block, closing, "c"),
        text("p\n```\n````\n\nc\n\nq\n")
    );
}

// --- the ids of the nodes around an edit ---

/// What is done inside a container.
#[derive(Clone, Copy, Debug)]
enum Inside<'a> {
    After(Named<'a>, &'a str),
    Before(Named<'a>, &'a str),
    Delete(Named<'a>),
}

impl Inside<'_> {
    fn is_done(self, workspace: &Workspace, path: &str) {
        let node = |named| node_named(workspace, path, named);
        match self {
            Inside::After(named, new) => {
                insert(workspace, path, Beside::After(node(named)), new).unwrap();
            }
            Inside::Before(named, new) => {
                insert(workspace, path, Beside::Before(node(named)), new).unwrap();
            }
            Inside::Delete(named) => {
                delete(workspace, path, node(named)).unwrap();
            }
        }
    }
}

/// Checks that each container keeps its id through the edit: it reads as the text given, a place
/// beside it can still be named, and a replace and a delete are refused as it has changed.
fn assert_followed(path: &str, before: &str, edit: Inside, containers: &[(Named, &str)]) {
    for line_end in ["\n", "\r\n"] {
        let in_the_file = |text: &str| text.replace('\n', line_end);
        for &(container, expected) in containers {
            let (workspace, _disk) = workspace_with(path, &in_the_file(before));
            let id = node_named(&workspace, path, container);
            edit.is_done(&workspace, path);
            let says = format!("{edit:?} in {before:?}, then {container:?}");

            let now = read(&workspace, path, id.clone());
            assert_eq!(now.map(|now| now.text), Ok(in_the_file(expected)), "{says}");
            for changing in [
                replace(&workspace, path, id.clone(), "x").map(|_| ()),
                delete(&workspace, path, id.clone()).map(|_| ()),
            ] {
                assert!(
                    matches!(changing, Err(Refusal::NodeChanged { .. })),
                    "{says}: {changing:?}"
                );
            }
            // A text that parses nowhere but in a comment, so only the place is judged.
            let beside = insert(&workspace, path, Beside::After(id), "# n");
            assert!(
                matches!(
                    beside,
                    Ok(_) | Err(Refusal::SharesALine { .. } | Refusal::BreaksTheParse)
                ),
                "{says}: {beside:?}"
            );
        }
    }
}

#[test]
fn a_toml_table_keeps_its_id() {
    let before = "[a]\nx = 1\n\ny = 2 # why\n\n[b]\nz = 1\n";
    let table = ("table", "[a]");
    let y = ("pair", "y = 2 # why");
    for (edit, after) in [
        (
            Inside::After(y, "n = 0"),
            "[a]\nx = 1\n\ny = 2 # why\n\nn = 0",
        ),
        (
            Inside::Before(("pair", "x = 1"), "n = 0"),
            "[a]\nn = 0\n\nx = 1\n\ny = 2 # why",
        ),
        (Inside::Delete(y), "[a]\nx = 1"),
        (Inside::Delete(("pair", "x = 1")), "[a]\n\ny = 2 # why"),
    ] {
        assert_followed(TOML, before, edit, &[(table, after)]);
    }
    let only = Inside::Delete(("pair", "z = 1"));
    assert_followed(TOML, before, only, &[(("table", "[b]"), "[b]")]);
}

#[test]
fn the_yaml_nodes_around_an_edit_keep_their_ids() {
    let before = "s:\n  - a: 1\n    b: 2\n  - c: 3\nt:\n  # one\n  d: 4\n  e: 5\n";
    let sequence = ("block_mapping_pair", "s:");
    let item = ("block_sequence_item", "- a: 1");
    let second = ("block_sequence_item", "- c: 3");
    let mapping = ("block_mapping", "a: 1");
    let b = ("block_mapping_pair", "b: 2");
    assert_followed(
        YAML,
        before,
        Inside::After(b, "n: 0"),
        &[
            (mapping, "a: 1\n    b: 2\n    n: 0"),
            (item, "- a: 1\n    b: 2\n    n: 0"),
            (
                ("block_sequence", "- a: 1"),
                "- a: 1\n    b: 2\n    n: 0\n  - c: 3",
            ),
            (sequence, "s:\n  - a: 1\n    b: 2\n    n: 0\n  - c: 3"),
        ],
    );
    assert_followed(
        YAML,
        before,
        Inside::Delete(b),
        &[(mapping, "a: 1"), (item, "- a: 1")],
    );
    assert_followed(
        YAML,
        before,
        Inside::After(second, "- n: 0"),
        &[
            (
                ("block_sequence", "- a: 1"),
                "- a: 1\n    b: 2\n  - c: 3\n  - n: 0",
            ),
            (sequence, "s:\n  - a: 1\n    b: 2\n  - c: 3\n  - n: 0"),
        ],
    );
    assert_followed(
        YAML,
        before,
        Inside::Before(item, "- n: 0"),
        &[
            (
                ("block_sequence", "- a: 1"),
                "- n: 0\n  - a: 1\n    b: 2\n  - c: 3",
            ),
            (sequence, "s:\n  - n: 0\n  - a: 1\n    b: 2\n  - c: 3"),
        ],
    );
    let t = ("block_mapping_pair", "t:");
    let inner = ("block_mapping", "# one");
    let whole = ("block_mapping", "s:");
    let e = ("block_mapping_pair", "e: 5");
    let d = ("block_mapping_pair", "d: 4");
    assert_followed(
        YAML,
        before,
        Inside::Before(d, "n: 0"),
        &[
            (inner, "n: 0\n  # one\n  d: 4\n  e: 5"),
            (t, "t:\n  n: 0\n  # one\n  d: 4\n  e: 5"),
        ],
    );
    assert_followed(
        YAML,
        before,
        Inside::Delete(d),
        &[(inner, "e: 5"), (t, "t:\n  e: 5")],
    );
    let without_e = before.strip_suffix("\n  e: 5\n").unwrap();
    assert_followed(
        YAML,
        before,
        Inside::Delete(e),
        &[
            (inner, "# one\n  d: 4"),
            (t, "t:\n  # one\n  d: 4"),
            (whole, without_e),
        ],
    );
    assert_followed(
        YAML,
        "t:\n  d: 4\nu: 1\n",
        Inside::Delete(d),
        &[(("block_mapping_pair", "t:"), "t:")],
    );
    assert_followed(
        YAML,
        "t: # why\n  d: 4\nu: 1\n",
        Inside::Delete(d),
        &[(("block_mapping_pair", "t: # why"), "t: # why")],
    );
}

#[test]
fn the_markdown_nodes_around_an_edit_keep_their_ids() {
    let before = "# A\n\np\n\n## B\n\nq\n\n- one\n- two\n\n# C\n\nr\n";
    let a = ("section", "# A");
    let b = ("section", "## B");
    let list = ("list", "- one");
    let two = ("list_item", "- two");
    let one = ("list_item", "- one");
    assert_followed(
        MARKDOWN,
        before,
        Inside::After(list, "new"),
        &[
            (a, "# A\n\np\n\n## B\n\nq\n\n- one\n- two\n\nnew"),
            (b, "## B\n\nq\n\n- one\n- two\n\nnew"),
        ],
    );
    assert_followed(
        MARKDOWN,
        before,
        Inside::After(two, "- new"),
        &[
            (list, "- one\n- two\n- new"),
            (b, "## B\n\nq\n\n- one\n- two\n- new"),
            (a, "# A\n\np\n\n## B\n\nq\n\n- one\n- two\n- new"),
        ],
    );
    assert_followed(
        MARKDOWN,
        before,
        Inside::Before(one, "- new"),
        &[(list, "- new\n- one\n- two")],
    );
    assert_followed(MARKDOWN, before, Inside::Delete(one), &[(list, "- two")]);
    assert_followed(
        MARKDOWN,
        before,
        Inside::Delete(two),
        &[(list, "- one"), (b, "## B\n\nq\n\n- one")],
    );
    assert_followed(
        MARKDOWN,
        before,
        Inside::Delete(list),
        &[(b, "## B\n\nq"), (a, "# A\n\np\n\n## B\n\nq")],
    );
    assert_followed(
        MARKDOWN,
        before,
        Inside::Delete(("paragraph", "r")),
        &[(("section", "# C"), "# C")],
    );
    // The new paragraph lands at the end of the section above, though the place is named by the one
    // below.
    assert_followed(
        MARKDOWN,
        "# A\n\np\n\n# C\n",
        Inside::Before(("section", "# C"), "new"),
        &[(a, "# A\n\np\n\nnew")],
    );
}

#[test]
fn the_json_nodes_around_an_edit_keep_their_ids() {
    let before =
        "{\n  \"o\": {\n    \"a\": 1,\n    \"b\": 2\n  },\n  \"p\": {\n    \"c\": 3\n  }\n}\n";
    let o = ("pair", "\"o\": {");
    let a = ("pair", "\"a\": 1");
    for (edit, after) in [
        (
            Inside::After(a, "\"n\": 0,"),
            "\"o\": {\n    \"a\": 1,\n    \"n\": 0,\n    \"b\": 2\n  }",
        ),
        (
            Inside::Before(a, "\"n\": 0,"),
            "\"o\": {\n    \"n\": 0,\n    \"a\": 1,\n    \"b\": 2\n  }",
        ),
        (Inside::Delete(a), "\"o\": {\n    \"b\": 2\n  }"),
    ] {
        assert_followed(JSON, before, edit, &[(o, after)]);
    }
    let p = ("pair", "\"p\": {");
    let only = Inside::Delete(("pair", "\"c\": 3"));
    assert_followed(JSON, before, only, &[(p, "\"p\": {\n  }")]);
}

/// Files with no line end after the last line, and with spaces after their lines.
#[test]
fn a_container_keeps_its_id_at_the_end_of_a_file_and_beside_spaces() {
    let y = ("pair", "y = 2");
    for (before, edit, after) in [
        (
            "[a]\nx = 1\ny = 2",
            Inside::After(y, "n = 0"),
            "[a]\nx = 1\ny = 2\nn = 0",
        ),
        ("[a]\nx = 1\ny = 2", Inside::Delete(y), "[a]\nx = 1\n"),
        (
            "[a]\nx = 1 \ny = 2  \n\n",
            Inside::After(y, "n = 0"),
            "[a]\nx = 1 \ny = 2  \nn = 0\n\n",
        ),
        (
            "[a]\nx = 1 \ny = 2  \n\n",
            Inside::Delete(y),
            "[a]\nx = 1 \n\n",
        ),
    ] {
        let (workspace, _disk) = workspace_with(TOML, before);
        let table = node_named(&workspace, TOML, ("table", "[a]"));
        edit.is_done(&workspace, TOML);
        assert_eq!(text_now(&workspace, TOML), after);
        let now = read(&workspace, TOML, table).map(|now| now.text);
        assert_eq!(now, text(after.trim_end()), "{edit:?} in {before:?}");
    }
}

// --- any edit of any node ---

/// A file to try edits in, with its nodes and the text of each.
struct Example {
    path: String,
    text: String,
    nodes: Vec<(NodeLine, String)>,
}

/// Small texts with what the files of this repository do not hold: comments in the place of a value,
/// block scalars of each sort, tight Markdown blocks and spaces after lines.
const SMALL_TEXTS: [(&str, &str); 13] = [
    (
        YAML,
        "job:\n  run: |\n    echo a\n  env:\n    # X: 1\n  if: b\nnext: 2\n",
    ),
    (
        YAML,
        "- |\n  a\n\n  b\n-\n  # why\n- c: >-\n    d\n  e: !t\n\n- f\n",
    ),
    (
        YAML,
        "# top\na:\n- 0\n\n- 1\n\n# x\n\n- 2 # two\n# about b\nb:\n  # one\n  c: 1  \n  d: 2",
    ),
    (YAML, "- a\n- b\n  # note\n\n- c\n    # odd\n- d\n"),
    (YAML, "  a: 1\n  b: 2\n"),
    (YAML, "a: 1\n---\nb:\n  c: 1\n...\n"),
    (
        TOML,
        "# l\n\na = [\n  1, # one\n  # two\n  2,\n]\n[[c]]\n[[c]]\n# why\nd = 1  \ne = \"\"\"\nx\n\n\"\"\"\n\n\n[f]",
    ),
    (
        JSON,
        "{\n  \"a\": [\n    1,\n    2\n  ],\n\n  \"b\": {\n    \"c\": 1\n  }\n}\n",
    ),
    (
        MARKDOWN,
        "# A\np\n## B\n- one\n  - in\n\n  more\n- two\n> q\n\n```sh\na\n\nb\n```\n# C\n",
    ),
    (
        MARKDOWN,
        "p\n\n    code\n\nq\n\n1. x\n2. y\n\n***\n\n<div>\nz\n</div>\n",
    ),
    (
        MARKDOWN,
        "| a |\n|---|\n| 1 |\n| 2 |\n\n## B\n\n- only\n\n## C\n\nend",
    ),
    (MARKDOWN, "```\n````\n\n- [ ] a\n- [x] b\n\n[l]: u\n"),
    (MARKDOWN, "\n\n# A\n\n\np\n\n\nq\n\n"),
];

/// The small texts, each with both line ends, and the files of the four languages here.
static EXAMPLES: LazyLock<Vec<Example>> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let small = SMALL_TEXTS.iter().flat_map(|(path, text)| {
        [text.to_string(), text.replace('\n', "\r\n")].map(|text| Example::new(path, text))
    });
    let files = files_of_the_four_languages(root).into_iter().map(|file| {
        let path = path_in_the_repository(root, &file);
        Example::new(&path, fs::read_to_string(&file).unwrap())
    });
    small.chain(files).collect()
});

/// What is tried on a node.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tried {
    Delete,
    Before,
    After,
}

/// How an edit left the lines of a file: the first and last of those taken out of the text before,
/// or put in the text now, both included.
struct Edited {
    lines: (usize, usize),
    /// Those lines as the reply gives them, with each line end a `\n`.
    text: String,
}

impl Example {
    fn new(path: &str, text: String) -> Example {
        let workspace = open_workspace_with(path, &text);
        let with_its_text = |node: NodeLine| {
            let now = read(&workspace, path, held(node.id)).unwrap();
            (node, now.text)
        };
        let nodes = all_nodes(&workspace, path);
        Example {
            nodes: nodes.into_iter().map(with_its_text).collect(),
            path: path.to_string(),
            text,
        }
    }

    fn is_markdown(&self) -> bool {
        self.path.ends_with(".md")
    }

    fn is_yaml(&self) -> bool {
        [".yaml", ".yml"].iter().any(|end| self.path.ends_with(end))
    }

    /// Each pair or item of a YAML file with the next one of its block: the one of its kind that
    /// starts at its column, with nothing between the two but comments and blank lines.
    fn neighbours_in_yaml(&self) -> Vec<(&NodeLine, &NodeLine)> {
        let lines = lines_of(&self.text);
        let indent = |node: &NodeLine| {
            let line = &lines[node.lines.0 - 1];
            line.len() - line.trim_start().len()
        };
        let stand_together = |node: &NodeLine, below: &NodeLine| {
            let between = lines.get(node.lines.1..below.lines.0 - 1);
            let says_nothing = |line: &String| is_blank(line) || line.trim_start().starts_with('#');
            below.kind == node.kind
                && indent(below) == indent(node)
                && between.is_some_and(|between| between.iter().all(says_nothing))
        };
        let nodes = self.nodes_that_start_a_line();
        let units = nodes
            .iter()
            .filter(|node| ["block_mapping_pair", "block_sequence_item"].contains(&&*node.kind));
        units
            .filter_map(|node| {
                let below = nodes.iter().find(|below| stand_together(node, below))?;
                Some((*node, *below))
            })
            .collect()
    }

    /// The nodes with nothing but white space before them on their first line: any other shares it.
    fn nodes_that_start_a_line(&self) -> Vec<&NodeLine> {
        let lines: Vec<&str> = self.text.lines().map(str::trim_start).collect();
        let starts_its_line = |node: &&NodeLine| {
            let line = lines.get(node.lines.0 - 1);
            line.is_some_and(|line| line.starts_with(node.first_line.trim_start()))
        };
        let nodes = self.nodes.iter().map(|(node, _)| node);
        nodes.filter(starts_its_line).collect()
    }

    /// A text of one line that can stand beside `node`.
    fn text_beside(&self, node: &NodeLine) -> String {
        let is_an_item = node.kind.contains("item");
        // `-`, or `3.` in a list with numbers: another mark would start another list.
        let mark = node.first_line.split(' ').next().unwrap();
        let text = match self.path.rsplit('.').next().unwrap() {
            "toml" => "new = 0",
            "json" => "\"new\": 0,",
            "md" if is_an_item => return format!("{mark} new"),
            "md" if node.kind == "pipe_table_row" => "| new |",
            "md" => "new",
            _ if is_an_item => "- new: 0",
            _ => "new: 0",
        };
        text.to_string()
    }

    /// Tries the edit in a fresh workspace, and checks what is left. Whether it was made.
    fn check(&self, node: &NodeLine, tried: Tried) -> bool {
        let workspace = open_workspace_with(&self.path, &self.text);
        let says = format!("{tried:?} {node:?} of {}:\n{}", self.path, self.text);
        match self.edited(&workspace, node, tried) {
            Ok(edited) => {
                let now = text_now(&workspace, &self.path);
                assert!(
                    now.is_empty() || all_nodes(&workspace, &self.path).len() > 1,
                    "{says}: a broken parse"
                );
                if self.text.contains("\r\n") {
                    assert!(!now.replace("\r\n", "").contains(['\r', '\n']), "{says}");
                }
                match tried {
                    Tried::Delete => self.check_what_was_taken_out(&edited, &now, &says),
                    _ => self.check_what_was_put_in(node, tried, &edited, &now, &says),
                }
                // With no text left the file has no node inside it to keep an id for.
                if !is_blank(&now) {
                    self.check_the_other_nodes(&workspace, &edited, node, tried, &says);
                }
                true
            }
            Err(
                Refusal::SharesALine { .. }
                | Refusal::NothingBesideTheRoot
                | Refusal::ChangesANodeBeside { .. }
                | Refusal::BreaksTheParse,
            ) => false,
            // `new: 0` put after a whole list, or before a whole document, is in neither: it joins the
            // mapping around the list, or that of the document above.
            Err(Refusal::LandsElsewhere { .. }) => {
                assert!(
                    ["block_sequence", "document"].contains(&node.kind.as_str()),
                    "{says}"
                );
                false
            }
            Err(refusal) => panic!("{says}: {refusal:?}"),
        }
    }

    fn edited(
        &self,
        workspace: &Workspace,
        node: &NodeLine,
        tried: Tried,
    ) -> Result<Edited, Refusal> {
        let id = held(node.id);
        let new = self.text_beside(node);
        let inserted = match tried {
            Tried::Delete => {
                let deleted = delete(workspace, &self.path, id)?;
                return Ok(Edited {
                    lines: deleted.lines,
                    text: deleted.text.replace("\r\n", "\n"),
                });
            }
            Tried::Before => insert(workspace, &self.path, Beside::Before(id), &new)?,
            Tried::After => insert(workspace, &self.path, Beside::After(id), &new)?,
        };
        Ok(Edited {
            lines: inserted.lines,
            text: inserted.text.replace("\r\n", "\n"),
        })
    }

    /// The lines the reply shows are gone, and with them only blank lines beside them: all of those
    /// on a side, or none.
    fn check_what_was_taken_out(&self, edited: &Edited, now: &str, says: &str) {
        let before = lines_of(&self.text);
        let (first, last) = edited.lines;
        assert_eq!(joined(&before[first - 1..last]), edited.text, "{says}");
        let (above, below) = (&before[..first - 1], &before[last..]);
        let without_blanks = |side: &[String]| side[..without_blank_ends(side)].to_vec();
        let reversed = |side: &[String]| side.iter().rev().cloned().collect::<Vec<_>>();
        let above_alone = without_blanks(above);
        let below_alone = reversed(&without_blanks(&reversed(below)));
        let ways = [
            [above, below].concat(),
            [&above_alone, below].concat(),
            [above, &below_alone].concat(),
            [above_alone, below_alone].concat(),
        ];
        assert!(ways.contains(&lines_of(now)), "{says}: left\n{now}");
    }

    /// The lines the reply shows are in, with the blank lines the rules ask for and no other, and
    /// every line of the text before is still there.
    fn check_what_was_put_in(
        &self,
        node: &NodeLine,
        tried: Tried,
        edited: &Edited,
        now: &str,
        says: &str,
    ) {
        let (before, now) = (lines_of(&self.text), lines_of(now));
        let (first, last) = edited.lines;
        assert_eq!(joined(&now[first - 1..last]), edited.text, "{says}");
        let reversed = |lines: &[String]| lines.iter().rev().cloned().collect::<Vec<_>>();
        // Seen from the node: its side first, and then what is beyond the new text.
        let (before, near, far) = match tried {
            Tried::Before => (
                reversed(&before),
                reversed(&now[last..]),
                reversed(&now[..first - 1]),
            ),
            _ => (before, now[..first - 1].to_vec(), now[last..].to_vec()),
        };
        let unit_end = without_blank_ends(&near);
        assert_eq!(near[..unit_end], before[..unit_end], "{says}");
        let beyond = &before[unit_end..];
        let added_beyond = far.len() - beyond.len();
        assert_eq!(far[added_beyond..], *beyond, "{says}");

        let gap = near.len() - unit_end;
        let least = usize::from(self.needs_a_blank_line_beside(node, tried));
        let is_text_below = beyond.first().is_some_and(|line| !is_blank(line));
        assert_eq!(
            added_beyond,
            if is_text_below { least } else { 0 },
            "{says}: beyond"
        );
        assert!(gap >= least, "{says}: {gap} blank lines");
        let blank_lines_there = |lines: &[String]| lines.iter().take_while(|l| is_blank(l)).count();
        let node_line = match tried {
            Tried::Before => before.len() - node.lines.1,
            _ => node.lines.0 - 1,
        };
        let on_the_other_side = (0..=node_line.min(before.len()))
            .map(|line| blank_lines_there(&reversed(&before[..line])))
            .collect::<Vec<_>>();
        let copied = gap == blank_lines_there(beyond) || on_the_other_side.contains(&gap);
        assert!(gap == least || copied, "{says}: {gap} blank lines");
    }

    fn needs_a_blank_line_beside(&self, node: &NodeLine, tried: Tried) -> bool {
        let is_the_opening_fence = self
            .nodes
            .iter()
            .any(|(block, _)| block.kind == "fenced_code_block" && block.lines.0 == node.lines.0);
        let needs_none = [
            "list_item",
            "code_fence_content",
            "pipe_table_header",
            "pipe_table_delimiter_row",
            "pipe_table_delimiter_cell",
            "pipe_table_row",
            "pipe_table_cell",
        ];
        match node.kind.as_str() {
            "fenced_code_block_delimiter" => is_the_opening_fence == (tried == Tried::Before),
            kind => self.is_markdown() && !needs_none.contains(&kind),
        }
    }

    /// Every other node still reads by its first id. One on lines outside the edit has its text as
    /// it was; one around the edit is followed too.
    fn check_the_other_nodes(
        &self,
        workspace: &Workspace,
        edited: &Edited,
        node: &NodeLine,
        tried: Tried,
        says: &str,
    ) {
        let (first, last) = match tried {
            Tried::Delete => edited.lines,
            _ => (usize::MAX, 0),
        };
        let is_gone = |other: &NodeLine| first <= other.lines.0 && other.lines.1 <= last;
        for (other, text) in self.nodes.iter().filter(|(other, _)| !is_gone(other)) {
            let now = read(workspace, &self.path, held(other.id)).map(|now| now.text);
            let is_around = other.lines.0 <= last && first <= other.lines.1;
            if now == Err(Refusal::NodeGone)
                && (self.may_join_what_it_parted(node, tried)
                    || (is_around && self.leaves_a_comment_to_another(edited)))
            {
                continue;
            }
            let now = now.unwrap_or_else(|refusal| panic!("{says}, then {other:?}: {refusal:?}"));
            let is_a_leaf = self.nodes.iter().all(|(inner, _)| {
                inner.id.position <= other.id.position || inner.lines.0 > other.lines.1
            });
            if is_a_leaf && !self.is_markdown() {
                assert_eq!(&now, text, "{says}, then {other:?}");
            }
        }
    }

    /// Whether the lines taken out of a YAML text stood beside a comment. It may then stand beside
    /// another node: without the `- 1` of `a:`, `- 1`, `# x`, a blank line and `- 2`, the comment is no
    /// longer between two items, so the sequence starts below it.
    fn leaves_a_comment_to_another(&self, edited: &Edited) -> bool {
        let lines = lines_of(&self.text);
        let (first, last) = edited.lines;
        let above = lines[..first - 1].iter().rfind(|line| !is_blank(line));
        let below = lines[last..].iter().find(|line| !is_blank(line));
        self.is_yaml()
            && above
                .into_iter()
                .chain(below)
                .any(|line| line.trim_start().starts_with('#'))
    }

    /// Whether the nodes on both sides of a Markdown node may become one without it, as two lists do
    /// without the paragraph between them, or a block may end where text is put in it. Their ids are
    /// then gone, which is said, and their text stays.
    fn may_join_what_it_parted(&self, node: &NodeLine, tried: Tried) -> bool {
        let parts_nothing = ["section", "pipe_table_row"];
        let lines_of_a_block = ["pipe_table_header", "pipe_table_delimiter_row"];
        let kind = node.kind.as_str();
        self.is_markdown()
            && match tried {
                Tried::Delete => !parts_nothing.contains(&kind),
                _ => lines_of_a_block.contains(&kind),
            }
    }
}

/// The lines of a text without their line ends. A line end at the end starts no line.
fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn joined(lines: &[String]) -> String {
    lines.join("\n")
}

fn is_blank(line: &str) -> bool {
    line.trim_ascii().is_empty()
}

/// How many of `lines` there are without the blank ones at the end.
fn without_blank_ends(lines: &[String]) -> usize {
    lines
        .iter()
        .rposition(|line| !is_blank(line))
        .map_or(0, |last| last + 1)
}

/// A workspace that holds the file open, so that a read does not parse it again.
fn open_workspace_with(path: &str, text: &str) -> Workspace {
    let (workspace, _disk) = Workspace::in_memory();
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(&workspace, &request).unwrap();
    workspace
}

/// The same cases on every run, and no file of failing ones, as in `workspace_delete`. A place in a
/// list has no simpler form, so none is looked for.
fn config() -> Config {
    Config {
        cases: 192,
        rng_seed: RngSeed::Fixed(20_261_225),
        failure_persistence: None,
        max_shrink_iters: 0,
        ..Config::default()
    }
}

#[test]
fn any_edit_leaves_the_other_lines_and_nodes() {
    let made = Cell::new(0);
    let tried = prop_oneof![Just(Tried::Delete), Just(Tried::Before), Just(Tried::After)];
    let cases = (any::<Index>(), any::<Index>(), tried);

    let outcome = TestRunner::new(config()).run(&cases, |(example, node, tried)| {
        let example = example.get(&EXAMPLES);
        let nodes = example.nodes_that_start_a_line();
        let node: &&NodeLine = node.get(&nodes);
        if example.check(node, tried) {
            made.set(made.get() + 1);
        }
        Ok(())
    });

    outcome.unwrap();
    assert!(made.get() > 80, "only {} were made", made.get());
}

#[test]
fn every_edit_of_the_small_texts_leaves_the_other_lines_and_nodes() {
    for example in &EXAMPLES[..2 * SMALL_TEXTS.len()] {
        for node in example.nodes_that_start_a_line() {
            for tried in [Tried::Delete, Tried::Before, Tried::After] {
                example.check(node, tried);
            }
        }
    }
}

/// Content put after a bare `---` is the first content of that document. It changes no value
/// beside it, so it is not refused.
#[test]
fn content_put_after_a_bare_document_marker_is_not_a_value_beside() {
    assert_eq!(
        with_after(YAML, "# conf\n---\n", ("document", "---"), "a: 1"),
        text("# conf\n---\na: 1\n")
    );
}

/// An item with nothing in it may gain content, but text put above it must not make it vanish:
/// in `k:\n  -\n`, a bare word before the `-` gives `w -`, one word, and the list is gone.
#[test]
fn a_word_put_above_an_empty_yaml_item_is_refused() {
    for before in ["k:\n  -\n", "-\n"] {
        let outcome = with_before(YAML, before, ("block_sequence_item", "-"), "w");
        assert!(
            matches!(outcome, Err(Refusal::ChangesANodeBeside { .. })),
            "{before:?}: {outcome:?}"
        );
    }
}

// --- YAML that would land outside the place asked for ---

const WORKFLOW: &str = "\
jobs:
  build:
    steps:
      - name: a
        run: x
      - name: b
        run: y
  test:
    steps: []
";

const ITEM_B: Named = ("block_sequence_item", "- name: b");
const RUN_Y: Named = ("block_mapping_pair", "run: y");

/// Checks that the edit is refused as landing elsewhere, with the column its first line starts at.
fn assert_lands_elsewhere(outcome: Result<String, Refusal>, column: usize) {
    let Err(Refusal::LandsElsewhere { column: said, .. }) = outcome else {
        panic!("expected a refusal: {outcome:?}");
    };
    assert_eq!(said, column);
}

#[test]
fn a_later_line_of_new_yaml_that_lands_outside_the_item_is_refused() {
    let (workspace, _disk) = workspace_with(YAML, WORKFLOW);
    let item = node_named(&workspace, YAML, ITEM_B);
    let before = all_nodes(&workspace, YAML);

    let refused = insert(&workspace, YAML, Beside::After(item), "- name: c\n  run: z");

    let landed = Refusal::LandsElsewhere {
        column: 7,
        text: NewText::SeveralLines,
    };
    assert_eq!(refused, Err(landed));
    assert_eq!(all_nodes(&workspace, YAML), before);
    assert_eq!(
        with_after(YAML, WORKFLOW, ITEM_B, "- name: c\n        run: z"),
        text(&WORKFLOW.replace("run: y\n", "run: y\n      - name: c\n        run: z\n"))
    );
}

#[test]
fn new_yaml_that_takes_in_what_stands_below_it_is_refused() {
    assert_lands_elsewhere(with_after(YAML, WORKFLOW, ITEM_B, "- name: c\nenv:"), 7);
    assert_lands_elsewhere(with_after(YAML, WORKFLOW, RUN_Y, "env:\nq:"), 9);
    let list = "k:\n- x\n- y\n";
    let x = ("block_sequence_item", "- x");
    assert_lands_elsewhere(with_after(YAML, list, x, "- z\nenv:"), 1);
    assert_lands_elsewhere(with_before(YAML, list, x, "a:"), 1);
    assert_lands_elsewhere(with_replaced(YAML, list, x, "- x\nenv:"), 1);
    let build = ("block_mapping_pair", "build: 1");
    let jobs = "jobs:\n  build: 1\n  test: 2\n";
    assert_lands_elsewhere(with_replaced(YAML, jobs, build, "build: 1\nenv:"), 3);

    // A key with no value, where nothing below goes further in, takes nothing in.
    assert_eq!(
        with_after(YAML, WORKFLOW, RUN_Y, "env:"),
        text(&WORKFLOW.replace("run: y\n", "run: y\n        env:\n"))
    );
}

/// `env:` has no value, so an item put after it would be its value, in the item of `b`.
#[test]
fn new_yaml_whose_first_line_lands_in_the_node_named_is_refused() {
    let before = "- name: b\n  env:\n";
    let env = ("block_mapping_pair", "env:");
    assert_lands_elsewhere(with_after(YAML, before, env, "- name: c"), 3);
}

#[test]
fn a_yaml_node_replaced_by_text_that_lands_outside_it_is_refused() {
    assert_lands_elsewhere(
        with_replaced(YAML, WORKFLOW, ITEM_B, "- name: b\n  run: z"),
        7,
    );
    let mapping = "é: 1\nb: 2\n";
    let value = ("integer_scalar", "1");
    assert_lands_elsewhere(with_replaced(YAML, mapping, value, "3\nc: 4"), 4);

    let two_items = "- name: b\n        run: z\n      - name: c";
    assert_eq!(
        with_replaced(YAML, WORKFLOW, ITEM_B, two_items),
        text(&WORKFLOW.replace("- name: b\n        run: y", two_items))
    );
    for (before, node, new) in [
        (WORKFLOW, RUN_Y, "run: |\n          y\n          z"),
        (WORKFLOW, RUN_Y, "# why\n        run: y"),
        (WORKFLOW, ("block_mapping_pair", "steps: []"), "x: 1"),
        ("k:\n  # c\n  a: 1\n", ("block_mapping_pair", "a: 1"), "x"),
        (mapping, value, "\n  c: 4\n  d: 5"),
        (mapping, value, "# none"),
        ("a: {b: 1, c: 2}\n", ("flow_pair", "b: 1"), "b: 1, d: 3"),
        ("a: 1\n", ("block_mapping_pair", "a: 1"), "a: 1\n---\nb: 2"),
    ] {
        let after = before.replacen(node.1, new, 1);
        assert_eq!(with_replaced(YAML, before, node, new), text(&after));
    }
}

/// The whole file, or a node around the place, may always be replaced by what was refused.
#[test]
fn replacing_a_yaml_node_around_the_place_is_the_way_out() {
    let moved = WORKFLOW.replace("run: y", "run: y\n  run: z");
    let (workspace, _disk) = workspace_with(YAML, WORKFLOW);
    let whole = held(all_nodes(&workspace, YAML)[0].id);
    replace(&workspace, YAML, whole, &moved).unwrap();
    assert_eq!(text_now(&workspace, YAML), moved);

    for before in ["", "\n", "# c\n", "a\n", WORKFLOW] {
        for after in ["a: 1\n", "- b\n", "# d\n", "\n", "a: 1\n---\nb: 2\n"] {
            let (workspace, _disk) = workspace_with(YAML, before);
            let whole = held(all_nodes(&workspace, YAML)[0].id);
            replace(&workspace, YAML, whole, after).unwrap();
            assert_eq!(text_now(&workspace, YAML), after, "{before:?}");
        }
    }

    let jobs = ("block_mapping_pair", "jobs:");
    assert_eq!(
        with_replaced(YAML, WORKFLOW, jobs, moved.trim_end()),
        text(&moved)
    );
}

#[test]
fn new_yaml_of_several_nodes_at_the_right_indent_goes_in() {
    let last_pair = ("block_mapping_pair", "b: 2");
    let item = ("block_sequence_item", "- b");
    for (before, node, new, after) in [
        (
            "t:\n  a: 1\n  b: 2\nu: 3\n",
            last_pair,
            "c: 3\n  d:\n    e: 4\n  # end",
            "t:\n  a: 1\n  b: 2\n  c: 3\n  d:\n    e: 4\n  # end\nu: 3\n",
        ),
        (
            "t:\n- a\n- b\nu: 3\n",
            item,
            "- c\n- d\n# end",
            "t:\n- a\n- b\n- c\n- d\n# end\nu: 3\n",
        ),
        // The only item of a list, by its own id and by that of the list.
        (
            "t:\n  - b\nu: 3\n",
            item,
            "- c: 1\n    d: 2\n  - e",
            "t:\n  - b\n  - c: 1\n    d: 2\n  - e\nu: 3\n",
        ),
        (
            "t:\n  - b\nu: 3\n",
            ("block_sequence", "- b"),
            "- c",
            "t:\n  - b\n  - c\nu: 3\n",
        ),
        (
            "- a\n- b\n",
            ("block_sequence", "- a"),
            "- c",
            "- a\n- b\n- c\n",
        ),
        // The comment that says what `env` may hold becomes the lead of its first pair.
        (
            "env: # why\n  # X: 1\nb: 2\n",
            ("comment", "# X: 1"),
            "Y: 2\n  Z: 3",
            "env: # why\n  # X: 1\n  Y: 2\n  Z: 3\nb: 2\n",
        ),
        // The key below which the comment stands holds it, though it is indented more.
        (
            "t:\n  b: 2\n    # odd\nu: 3\n",
            last_pair,
            "c: 3\n  d:",
            "t:\n  b: 2\n  c: 3\n  d:\n    # odd\nu: 3\n",
        ),
        (
            "a: 1\nb: 2\n",
            last_pair,
            "c: 3\n---\nd: 4",
            "a: 1\nb: 2\nc: 3\n---\nd: 4\n",
        ),
    ] {
        assert_eq!(with_after(YAML, before, node, new), text(after));
        let crlf = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(
            with_after(YAML, &crlf(before), node, &crlf(new)),
            text(&crlf(after))
        );
    }
}

/// The indent is looks in the other languages, so a wrong one is accepted.
#[test]
fn text_of_another_language_never_lands_elsewhere() {
    for (path, before, node, new) in [
        (
            TOML,
            "[a]\nx = 1\n\n[b]\ny = 2\n",
            ("pair", "x = 1"),
            "z = 3\n[c]",
        ),
        (
            MARKDOWN,
            "- a\n- b\n\n# T\n",
            ("list_item", "- a"),
            "- c\n\n# U",
        ),
        (
            JSON,
            "{\n  \"a\": 1,\n  \"b\": 2\n}\n",
            ("pair", "\"a\": 1"),
            "\"c\": 3,\n\"d\": 4,",
        ),
    ] {
        with_after(path, before, node, new).unwrap();
        with_replaced(path, before, node, new.trim_end_matches(',')).unwrap();
    }
}

/// The document that the text ends with is new, and takes in nothing. A new one at the start would
/// part `c: 3` from the pairs beside it.
#[test]
fn new_yaml_that_ends_with_a_document_goes_in_at_the_end_only() {
    let before = "a: 1\nb: 2\n";
    let a = ("block_mapping_pair", "a: 1");
    let b = ("block_mapping_pair", "b: 2");
    let new = "c: 3\n---\nd: 4";
    assert_eq!(
        with_after(YAML, before, b, new),
        text("a: 1\nb: 2\nc: 3\n---\nd: 4\n")
    );
    assert_lands_elsewhere(with_after(YAML, before, a, new), 1);
    assert_lands_elsewhere(with_before(YAML, before, a, new), 1);
}

/// `new:` in the place of the comment takes the list in, though all that stands around the list is
/// a key above it, or nothing at all.
#[test]
fn a_yaml_comment_replaced_by_a_key_that_takes_in_the_block_below_is_refused() {
    for before in ["k:\n  # c\n  - a\n", "-\n  # c\n  - a\n"] {
        assert_lands_elsewhere(with_replaced(YAML, before, ("comment", "# c"), "new:"), 3);
    }
}

/// Of the item only its `-` is left, which is no node: the item is still the block the text belongs
/// in, and the list around it is not.
#[test]
fn a_yaml_item_whose_whole_content_is_replaced_keeps_the_new_text() {
    let before = "containers:\n- args: [a]\n- image: x\n";
    let pair = ("block_mapping_pair", "args: [a]");
    let mapping = ("block_mapping", "args: [a]");
    for node in [pair, mapping] {
        for new in ["args:\n- a\n- b", "zz:\n- a", "# c\n- a", "zz\n- a"] {
            assert_lands_elsewhere(with_replaced(YAML, before, node, new), 3);
        }
        for new in [
            "args:\n  - a\n  - b",
            "args: 1\n  b: 2",
            "# c\n  args: 1",
            "- a\n  - b",
            "zz",
            "# c",
        ] {
            assert_eq!(
                with_replaced(YAML, before, node, new),
                text(&before.replace("args: [a]", new))
            );
        }
    }
    let nested = "-\n  # c\n  - a\n";
    let item = ("block_sequence_item", "- a");
    assert_lands_elsewhere(with_replaced(YAML, nested, item, "- a\n- b"), 3);
    assert_lands_elsewhere(with_replaced(YAML, nested, item, "# d\n- b"), 3);
}

/// Each pair and item of the YAML files here and of the small texts, taken out with its lead and put
/// back below its neighbour, or beside itself, with every line at the indent it had.
#[test]
fn a_yaml_unit_moved_past_its_neighbour_never_lands_elsewhere() {
    let mut moved = 0;
    for example in EXAMPLES.iter().filter(|example| example.is_yaml()) {
        for (node, neighbour) in example.neighbours_in_yaml() {
            let workspace = open_workspace_with(&example.path, &example.text);
            let unit = delete(&workspace, &example.path, held(node.id)).unwrap();
            let beside = Beside::After(held(neighbour.id));
            let outcome = insert(&workspace, &example.path, beside, &unit.text);
            assert!(outcome.is_ok(), "{node:?} of {}: {outcome:?}", example.path);

            for beside in [Beside::Before, Beside::After] {
                let workspace = open_workspace_with(&example.path, &example.text);
                let outcome = insert(&workspace, &example.path, beside(held(node.id)), &unit.text);
                assert!(outcome.is_ok(), "{node:?} of {}: {outcome:?}", example.path);
            }
            moved += 1;
        }
    }
    assert!(moved > 50, "only {moved} were moved");
}

/// The comment would be a line of the text.
#[test]
fn a_yaml_node_replaced_by_text_that_changes_a_value_beside_it_is_refused() {
    let before = "k: 1\n  # c\nb: 2\n";
    for new in ["|", "|\n  x\nz: |"] {
        let outcome = with_replaced(YAML, before, ("integer_scalar", "1"), new);
        assert!(
            matches!(outcome, Err(Refusal::ChangesANodeBeside { .. })),
            "{new:?}: {outcome:?}"
        );
    }
}
