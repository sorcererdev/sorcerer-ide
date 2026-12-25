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
use sorcerer_ide::workspace::{Author, Beside, FilePath, HeldNode, NodeLine, NodeNow, Refusal};
use support::{files_of_the_four_languages, held};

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

// --- the files of this repository ---

/// A file of this repository, with its nodes and the text of each.
struct RealFile {
    path: String,
    text: String,
    nodes: Vec<(NodeLine, String)>,
}

/// The files of the four languages in this repository.
static REAL_FILES: LazyLock<Vec<RealFile>> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    files_of_the_four_languages(root)
        .iter()
        .map(|file| RealFile::read(file.strip_prefix(root).unwrap(), file))
        .collect()
});

impl RealFile {
    fn read(path: &Path, on_disk: &Path) -> RealFile {
        let path = path.to_str().unwrap().replace('\\', "/");
        let text = fs::read_to_string(on_disk).unwrap();
        let workspace = open_workspace_with(&path, &text);
        let with_its_text = |node: NodeLine| {
            let now = read(&workspace, &path, held(node.id)).unwrap();
            (node, now.text)
        };
        let nodes = all_nodes(&workspace, &path);
        RealFile {
            nodes: nodes.into_iter().map(with_its_text).collect(),
            path,
            text,
        }
    }

    /// The nodes with nothing but white space before them on their first line: any other shares it.
    fn nodes_that_start_a_line(&self) -> Vec<&NodeLine> {
        let lines: Vec<&str> = self.text.lines().map(str::trim_start).collect();
        let starts_its_line = |node: &&NodeLine| {
            let line = lines.get(node.lines.0 - 1);
            line.is_some_and(|line| line.starts_with(&node.first_line))
        };
        let nodes = self.nodes.iter().map(|(node, _)| node);
        nodes.filter(starts_its_line).collect()
    }

    /// Deletes `node` in a fresh workspace, and checks what is left. Whether it was deleted.
    fn check_without(&self, node: &NodeLine) -> bool {
        let workspace = open_workspace_with(&self.path, &self.text);
        let says = format!("deleted {node:?} of {}", self.path);
        match delete(&workspace, &self.path, held(node.id)) {
            Ok(deleted) => {
                self.check_the_lines(&workspace, &deleted, &says);
                self.check_the_other_nodes(&workspace, &deleted, node, &says);
                true
            }
            Err(
                Refusal::SharesALine { .. }
                | Refusal::NothingBesideTheRoot
                | Refusal::BreaksTheParse,
            ) => false,
            Err(refusal) => panic!("{says}: {refusal:?}"),
        }
    }

    /// The text still parses, and only the lines the reply shows are gone, blank ones aside.
    fn check_the_lines(&self, workspace: &Workspace, deleted: &Deleted, says: &str) {
        let (first, last) = deleted.lines;
        let is_blank = |line: &&str| line.trim_ascii().is_empty();
        let shown: Vec<&str> = lines_from(&self.text, first)
            .take(last + 1 - first)
            .collect();
        assert_eq!(shown.join("\n"), deleted.text, "{says}");
        let outside = self.text.lines().take(first - 1);
        let expected: Vec<&str> = outside
            .chain(lines_from(&self.text, last + 1))
            .filter(|line| !is_blank(line))
            .collect();
        let now = text_now(workspace, &self.path);
        assert!(
            now.is_empty() || all_nodes(workspace, &self.path).len() > 1,
            "{says}: a broken parse"
        );
        let left: Vec<&str> = now.lines().filter(|line| !is_blank(line)).collect();
        assert_eq!(left, expected, "{says}");
    }

    /// Every node on lines outside the deleted ones still reads by its first id, with its text.
    fn check_the_other_nodes(
        &self,
        workspace: &Workspace,
        deleted: &Deleted,
        node: &NodeLine,
        says: &str,
    ) {
        let (first, last) = deleted.lines;
        let is_outside = |other: &NodeLine| other.lines.1 < first || last < other.lines.0;
        for (other, text) in self.nodes.iter().filter(|(other, _)| is_outside(other)) {
            let now = read(workspace, &self.path, held(other.id)).map(|now| now.text);
            if now == Err(Refusal::NodeGone) && self.may_join_what_it_parted(node) {
                continue;
            }
            assert_eq!(now.as_ref(), Ok(text), "{says}, then read {other:?}");
        }
    }

    /// Whether the nodes on both sides of `node` may become one without it, as two Markdown lists
    /// do without the paragraph between them. Their ids are then gone, which is said, and their
    /// text stays.
    fn may_join_what_it_parted(&self, node: &NodeLine) -> bool {
        let parts_nothing = ["section", "pipe_table_row"];
        self.path.ends_with(".md") && !parts_nothing.contains(&node.kind.as_str())
    }
}

/// The lines of `text` from `first` on, counted from 1.
fn lines_from(text: &str, first: usize) -> impl Iterator<Item = &str> {
    text.lines().skip(first - 1)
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

/// The same cases on every run, and no file of failing ones, as in `workspace_delete`.
fn config() -> Config {
    Config {
        cases: 128,
        rng_seed: RngSeed::Fixed(20_261_225),
        failure_persistence: None,
        ..Config::default()
    }
}

#[test]
fn any_node_of_a_real_file_deleted_leaves_the_others() {
    let deleted = Cell::new(0);

    let tried = TestRunner::new(config()).run(&any::<(Index, Index)>(), |(file, node)| {
        let file = file.get(&REAL_FILES);
        let nodes = file.nodes_that_start_a_line();
        let node: &&NodeLine = node.get(&nodes);
        if file.check_without(node) {
            deleted.set(deleted.get() + 1);
        }
        Ok(())
    });

    tried.unwrap();
    assert!(deleted.get() > 40, "only {} were deleted", deleted.get());
}
