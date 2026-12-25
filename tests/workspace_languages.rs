//! The nodes of TOML, YAML, Markdown and JSON files: which there are, where each one ends, and
//! which node a comment stands beside.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::{Author, FilePath, NodeLine, Refusal};
use support::held;

const TWO_TABLES: &str = "[a] # head\nx = 1 # why\n\n# about b\n# more b\n[b]\ny = 2\n";

/// A node as `nodes` lists it, with its text.
#[derive(Clone, Debug, PartialEq)]
struct Listed {
    kind: String,
    lines: (usize, usize),
    first_line: String,
    text: String,
}

/// The nodes of a file that holds `text`, in the order `nodes` gives them. The first is the file
/// and the second the grammar's root.
fn listed(path: &str, text: &str) -> Vec<Listed> {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    listed_in(&workspace, path)
}

/// The same for a file the workspace makes and so holds open: each node is then read from the one
/// tree, where a file that is not open is parsed again for each, too slow for a long one.
fn listed_when_open(path: &str, text: &str) -> Vec<Listed> {
    let (workspace, _disk) = Workspace::in_memory();
    let request = CreateFileRequest {
        file: FilePath::new(path).unwrap(),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(&workspace, &request).unwrap();
    listed_in(&workspace, path)
}

fn listed_in(workspace: &Workspace, path: &str) -> Vec<Listed> {
    let request = NodesRequest {
        file: FilePath::new(path).unwrap(),
        kind: None,
        lines: None,
    };
    let with_its_text = |line: NodeLine| Listed {
        text: text_of(workspace, path, &line),
        kind: line.kind,
        lines: line.lines,
        first_line: line.first_line,
    };
    let lines = nodes(workspace, &request).unwrap();
    lines.into_iter().map(with_its_text).collect()
}

fn text_of(workspace: &Workspace, path: &str, line: &NodeLine) -> String {
    let request = ReadNodeRequest {
        file: FilePath::new(path).unwrap(),
        node: held(line.id),
    };
    read_node(workspace, &request).unwrap().text
}

fn kinds(listed: &[Listed]) -> Vec<&str> {
    listed.iter().map(|node| node.kind.as_str()).collect()
}

/// The (lines, first line) of each node of `kind`.
fn of_kind<'a>(listed: &'a [Listed], kind: &str) -> Vec<((usize, usize), &'a str)> {
    listed
        .iter()
        .filter(|node| node.kind == kind)
        .map(|node| (node.lines, node.first_line.as_str()))
        .collect()
}

/// The position of the one node of `kind` whose first line is `first_line`.
fn position_of(listed: &[Listed], kind: &str, first_line: &str) -> usize {
    let is_it = |node: &Listed| node.kind == kind && node.first_line == first_line;
    let found: Vec<usize> = (0..listed.len()).filter(|at| is_it(&listed[*at])).collect();
    assert_eq!(found.len(), 1, "{kind} {first_line:?} in {listed:#?}");
    found[0]
}

/// The position of the node around the one `position_of` finds: the nearest earlier node whose
/// lines and text take it in. No text of this file holds a comment twice.
fn around(listed: &[Listed], kind: &str, first_line: &str) -> usize {
    let inner = &listed[position_of(listed, kind, first_line)];
    let takes_it_in = |outer: &Listed| {
        outer.lines.0 <= inner.lines.0
            && inner.lines.1 <= outer.lines.1
            && outer.text.contains(&inner.text)
    };
    (0..position_of(listed, kind, first_line))
        .rfind(|at| takes_it_in(&listed[*at]))
        .unwrap()
}

// --- TOML ---

#[test]
fn a_comment_above_a_toml_table_stands_beside_it() {
    let listed = listed("a.toml", TWO_TABLES);

    assert_eq!(
        of_kind(&listed, "table"),
        [((1, 2), "[a] # head"), ((6, 7), "[b]")]
    );
    assert_eq!(around(&listed, "comment", "# about b"), 1);
    assert_eq!(around(&listed, "comment", "# more b"), 1);
    assert_eq!(listed[around(&listed, "comment", "# head")].kind, "table");
    assert_eq!(listed[around(&listed, "comment", "# why")].kind, "pair");
}

#[test]
fn a_comment_with_a_blank_line_below_it_stays_in_its_toml_table() {
    let listed = listed("a.toml", "[a]\nx = 1\n# tail\n\n# about b\n[b]\n");

    assert_eq!(
        of_kind(&listed, "table"),
        [((1, 3), "[a]"), ((6, 6), "[b]")]
    );
    assert_eq!(listed[around(&listed, "comment", "# tail")].kind, "table");
    assert_eq!(around(&listed, "comment", "# about b"), 1);
}

#[test]
fn a_toml_table_of_a_header_alone_keeps_its_bracket() {
    let listed = listed(
        "a.toml",
        "[a]\n# about b\n[[b]]\n# about c\n[[b]]\n# last\n",
    );

    assert_eq!(listed[position_of(&listed, "table", "[a]")].text, "[a]");
    assert_eq!(
        of_kind(&listed, "table_array_element"),
        [((3, 3), "[[b]]"), ((5, 6), "[[b]]")]
    );
    assert_eq!(around(&listed, "comment", "# about b"), 1);
    assert_eq!(around(&listed, "comment", "# about c"), 1);
}

#[test]
fn a_comment_on_the_header_of_a_toml_table_stays_when_a_table_is_directly_below() {
    let listed = listed("a.toml", "[a] # head\n[b]\n");

    assert_eq!(
        of_kind(&listed, "table"),
        [((1, 1), "[a] # head"), ((2, 2), "[b]")]
    );
}

#[test]
fn no_toml_node_ends_with_a_carriage_return() {
    let with_crlf = listed("a.toml", &TWO_TABLES.replace('\n', "\r\n"));

    let inner = &with_crlf[2..];
    assert!(inner.iter().all(|node| !node.text.ends_with('\r')));
    let as_listed = |node: &Listed| (node.kind.clone(), node.lines, node.first_line.clone());
    let with_lf = listed("a.toml", TWO_TABLES);
    assert!(
        with_crlf
            .iter()
            .map(as_listed)
            .eq(with_lf.iter().map(as_listed))
    );
}

// --- YAML ---

const NESTED_MAPPINGS: &str = "b:\n  # first\n  c: 1\n  d:\n    e: 2 # deep\n# about f\nf: 3\n";

#[test]
fn a_comment_above_the_first_pair_of_a_yaml_mapping_is_in_the_mapping() {
    let listed = listed("a.yaml", NESTED_MAPPINGS);

    let mapping = around(&listed, "comment", "# first");
    assert_eq!(listed[mapping].kind, "block_mapping");
    assert_eq!(listed[mapping].lines, (2, 5));
    assert_eq!(around(&listed, "block_mapping_pair", "c: 1"), mapping);
}

#[test]
fn a_comment_below_a_nested_yaml_mapping_stands_at_its_own_indent() {
    let listed = listed("a.yaml", NESTED_MAPPINGS);

    let whole = around(&listed, "block_mapping_pair", "f: 3");
    assert_eq!(listed[whole].lines, (1, 7));
    assert_eq!(around(&listed, "block_mapping_pair", "b:"), whole);
    assert_eq!(around(&listed, "comment", "# about f"), whole);
    assert_eq!(
        listed[position_of(&listed, "block_mapping_pair", "b:")].lines,
        (1, 5)
    );
    assert_eq!(
        around(&listed, "comment", "# deep"),
        around(&listed, "block_mapping_pair", "e: 2")
    );
}

#[test]
fn a_comment_between_yaml_items_stands_beside_them() {
    let text = "f:\n  - x\n  # ly\n  - y: 1\n    z: 2\n\n  # after\n  - w\n";
    let listed = listed("a.yaml", text);

    let sequence = around(&listed, "block_sequence_item", "- x");
    assert_eq!(listed[sequence].kind, "block_sequence");
    assert_eq!(around(&listed, "comment", "# ly"), sequence);
    assert_eq!(around(&listed, "comment", "# after"), sequence);
    assert_eq!(
        of_kind(&listed, "block_sequence_item"),
        [((2, 2), "- x"), ((4, 5), "- y: 1"), ((8, 8), "- w")]
    );
}

#[test]
fn each_of_several_yaml_comments_goes_to_its_own_indent() {
    let text = "a:\n  b:\n    c: 1\n    # in b\n  # in a\n  # too\n# outside\nd: 2\n";
    let listed = listed("a.yaml", text);

    let first_line_around = |comment| {
        listed[around(&listed, "comment", comment)]
            .first_line
            .clone()
    };
    assert_eq!(first_line_around("# in b"), "c: 1");
    assert_eq!(first_line_around("# in a"), "b:");
    assert_eq!(first_line_around("# too"), "b:");
    assert_eq!(first_line_around("# outside"), "a:");
}

#[test]
fn a_comment_below_a_yaml_sequence_that_is_not_indented_stands_beside_the_pairs() {
    let listed = listed("a.yaml", "c:\n- 1\n# about d\nd: 2\n");

    let mapping = around(&listed, "block_mapping_pair", "d: 2");
    assert_eq!(around(&listed, "comment", "# about d"), mapping);
    assert_eq!(around(&listed, "block_mapping_pair", "c:"), mapping);
    assert_eq!(of_kind(&listed, "block_sequence"), [((2, 2), "- 1")]);
}

#[test]
fn a_comment_between_yaml_items_that_are_not_indented_stands_beside_them() {
    let listed = listed("a.yaml", "c:\n- 1\n# about 2\n- 2\n");

    let sequence = around(&listed, "block_sequence_item", "- 2");
    assert_eq!(listed[sequence].kind, "block_sequence");
    assert_eq!(around(&listed, "comment", "# about 2"), sequence);
}

#[test]
fn a_comment_above_the_first_yaml_item_is_in_the_sequence() {
    let listed = listed("a.yaml", "f:\n  # one\n  # two\n  - x\n");

    let sequence = around(&listed, "block_sequence_item", "- x");
    assert_eq!(listed[sequence].lines, (2, 4));
    assert_eq!(around(&listed, "comment", "# one"), sequence);
    assert_eq!(around(&listed, "comment", "# two"), sequence);
}

#[test]
fn a_comment_directly_above_the_first_yaml_pair_is_in_the_document() {
    let listed = listed("a.yaml", "# top\na: 1\n");

    assert_eq!(
        kinds(&listed)[..5],
        ["file", "stream", "document", "block_mapping", "comment"]
    );
    assert_eq!(
        around(&listed, "comment", "# top"),
        around(&listed, "block_mapping_pair", "a: 1")
    );
}

#[test]
fn a_comment_with_a_blank_line_below_it_stays_outside_the_yaml_document() {
    let listed = listed("a.yaml", "# licence\n\na: 1\n");

    assert_eq!(around(&listed, "comment", "# licence"), 1);
    assert_eq!(of_kind(&listed, "document"), [((3, 3), "a: 1")]);
}

#[test]
fn a_yaml_word_is_one_node() {
    let listed = listed("a.yaml", "a: 1\n");

    assert_eq!(
        kinds(&listed)[4..],
        ["block_mapping_pair", "string_scalar", "integer_scalar"]
    );
}

#[test]
fn both_yaml_names_give_the_same_nodes() {
    assert_eq!(
        listed("a.yml", NESTED_MAPPINGS),
        listed("a.yaml", NESTED_MAPPINGS)
    );
}

// The YAML grammar stops the whole program at 254 open blocks (see `yaml_guard.rs`), so were its
// guard to fail, these tests would not fail one by one: the test program would be aborted.

#[test]
fn a_yaml_text_nested_too_deep_is_one_node() {
    let growing = |line: &str, count: usize| -> String {
        let nested = |depth| format!("{}{line}\n", " ".repeat(depth));
        (0..count).map(nested).collect()
    };
    let items_on_one_line = |count| "- ".repeat(count) + "x\n";
    for (text, expected) in [
        (items_on_one_line(140), "block_sequence_item"),
        (growing("k:", 140), "block_mapping_pair"),
    ] {
        assert_eq!(
            of_kind(&listed_when_open("a.yaml", &text), expected).len(),
            140
        );
    }
    for text in [
        items_on_one_line(141),
        growing("k:", 141),
        items_on_one_line(254),
        growing("k:", 254),
        "? ".repeat(100_000),
        growing("- k:", 2_000),
        growing("- k:\r", 2_000),
        "- - - -\n".to_string() + &growing("  - ? -", 300),
    ] {
        assert_eq!(
            kinds(&listed("a.yaml", &text)),
            ["file"],
            "{} bytes",
            text.len()
        );
    }
}

#[test]
fn a_broken_yaml_text_nested_too_deep_is_one_node() {
    let items = "- ".repeat(300);
    let broken =
        ["\"a\" ", "}\n", "a: b: ", "\ta: 1\n", "'\n"].map(|start| start.to_string() + &items);
    let one_after_another = "\"a\" - ".repeat(300);
    for text in broken.iter().chain([&one_after_another]) {
        assert_eq!(kinds(&listed("a.yaml", text)), ["file"], "{:?}", &text[..8]);
    }
}

/// The scanner counts columns and lines in 16 bits, so the guard has a limit for each. After 65,536
/// spaces it would be at column 2 again, and read on as if nothing were wrong.
#[test]
fn a_yaml_text_too_wide_or_too_long_for_the_scanner_is_one_node() {
    let two_items = |spaces| format!("- {}- x\n", " ".repeat(spaces));
    let wide_enough = listed_when_open("a.yaml", &two_items(30_000));
    assert_eq!(of_kind(&wide_enough, "block_sequence_item").len(), 2);
    assert_eq!(kinds(&listed("a.yaml", &two_items(65_536))), ["file"]);

    let nested_140_deep = |lines| "- ".repeat(140) + "x\n" + &"\n".repeat(lines);
    let short_enough = listed_when_open("a.yaml", &nested_140_deep(30_000));
    assert_eq!(of_kind(&short_enough, "block_sequence_item").len(), 140);
    assert_eq!(kinds(&listed("a.yaml", &nested_140_deep(40_000))), ["file"]);
}

#[test]
fn an_edit_that_would_nest_yaml_too_deep_is_refused() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("a.yaml", "a: 1\n");
    let request = NodesRequest {
        file: FilePath::new("a.yaml").unwrap(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let whole = nodes(&workspace, &request).unwrap().remove(0);

    let replaced = replace_node(
        &workspace,
        &ReplaceNodeRequest {
            file: request.file,
            node: held(whole.id),
            text: "- ".repeat(300),
            author: Author::Person,
        },
    );

    assert!(
        matches!(replaced, Err(Refusal::BreaksTheParse)),
        "{replaced:?}"
    );
}

#[test]
fn a_long_flat_yaml_text_is_not_too_deep() {
    let many_pairs = "- a: 1 # - ? : \n  b: 'x - y'\n".repeat(1_000);
    let one_long_line = format!("a: {{{}}}\n", "\"k\": 1, ".repeat(1_000));
    let prose_in_a_line = format!("a: \"{}\"\n", "- one: two? - three\\n".repeat(1_000));
    for text in [many_pairs, one_long_line, prose_in_a_line] {
        let request = CreateFileRequest {
            file: FilePath::new("a.yaml").unwrap(),
            text,
            author: Author::Person,
        };
        let (workspace, _disk) = Workspace::in_memory();
        assert!(create_file(&workspace, &request).is_ok());
    }
}

// --- Markdown ---

const SECTIONS: &str = "# T\n\npara\n\n## S\n\n- one\n  - in\n  - in2\n- two\n\n> q1\n>\n> q2\n\n\
                        | a |\n|---|\n| 1 |\n\n## Last\n\nend\n";

#[test]
fn a_markdown_section_ends_at_its_last_text() {
    let listed = listed("a.md", SECTIONS);

    let section = &listed[position_of(&listed, "section", "## S")];
    assert_eq!(section.lines, (5, 18));
    assert!(section.text.ends_with("| 1 |"));
}

#[test]
fn a_nested_markdown_item_ends_on_its_own_line() {
    let listed = listed("a.md", SECTIONS);

    let item = &listed[position_of(&listed, "list_item", "- in")];
    assert_eq!((item.lines, item.text.as_str()), ((8, 8), "- in"));
}

#[test]
fn a_quoted_markdown_paragraph_ends_before_the_next_quote_mark() {
    let listed = listed("a.md", SECTIONS);

    let paragraph = &listed[position_of(&listed, "paragraph", "q1")];
    assert_eq!(paragraph.text, "q1");
}

#[test]
fn a_markdown_block_loses_every_quote_mark_after_its_text() {
    let listed = listed("a.md", "> - x\n>   y\n>\n>\n> end >\n");

    let item = &listed[position_of(&listed, "list_item", "- x")];
    assert_eq!(item.text, "- x\n>   y");
    let last = &listed[position_of(&listed, "paragraph", "end >")];
    assert_eq!(last.text, "end >");
}

#[test]
fn the_words_of_markdown_are_not_nodes() {
    let listed = listed("a.md", SECTIONS);

    let left_out = ["inline", "block_continuation"];
    assert!(!kinds(&listed).iter().any(|kind| left_out.contains(kind)));
}

// --- JSON ---

#[test]
fn a_json_file_has_nodes() {
    let listed = listed("a.json", "{\n  \"a\": 1\n}\n");

    assert_eq!(of_kind(&listed, "object"), [((1, 3), "{")]);
    assert_eq!(of_kind(&listed, "pair"), [((2, 2), "\"a\": 1")]);
    assert_eq!(of_kind(&listed, "string"), [((2, 2), "\"a\"")]);
    assert_eq!(of_kind(&listed, "number"), [((2, 2), "1")]);
}

// --- every language ---

#[test]
fn deep_nesting_that_no_grammar_stops_at_is_read() {
    let brackets = "[".repeat(10_000) + &"]".repeat(10_000);
    let deep = [
        ("a.json", brackets.clone()),
        ("a.toml", format!("a = {brackets}\n")),
        ("a.yaml", format!("a: {brackets}\n")),
        ("a.md", "> ".repeat(1_000) + "x\n"),
        ("a.md", "- ".repeat(1_000) + "x\n"),
        ("a.md", "1. ".repeat(1_000) + "x\n"),
        (
            "a.md",
            (0..1_000)
                .map(|depth| "  ".repeat(depth) + "- x\n")
                .collect(),
        ),
    ];
    for (path, text) in deep {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(path, &text);
        let request = NodesRequest {
            file: FilePath::new(path).unwrap(),
            kind: None,
            lines: None,
        };
        // A text that did not parse would be one node. Markdown stops at a few hundred blocks inside
        // one another, and takes the marks after them for words.
        let read = nodes(&workspace, &request).unwrap().len();
        assert!(read > 500, "{path}: {read} nodes");
    }
}

#[test]
fn a_no_break_space_is_text() {
    let yaml = listed("a.yaml", "a: x\u{a0}\n");
    assert_eq!(yaml.last().unwrap().text, "x\u{a0}");

    let markdown = listed("a.md", "para\u{a0} \t\n\nnext\n");
    assert_eq!(markdown[3].text, "para\u{a0}");

    // The item's value is a no-break space, so the comment above it is not the last thing in it.
    let comment_inside = listed("a.yaml", "- \n\n# c\n  \u{a0}\n");
    let item = position_of(&comment_inside, "block_sequence_item", "- ");
    assert_eq!(comment_inside[item].lines, (1, 4));
}

#[test]
fn a_file_of_no_known_language_is_one_node() {
    for path in ["LICENSE", "a.txt"] {
        assert_eq!(kinds(&listed(path, "a: 1\n")), ["file"], "{path}");
    }
}

#[test]
fn a_broken_text_is_one_node() {
    let broken = [
        ("a.toml", "[a\nx = 1\n"),
        ("a.yaml", "a: [1\nb: 2\n"),
        ("a.json", "{\"a\": 1,}\n"),
    ];
    for (path, text) in broken {
        assert_eq!(kinds(&listed(path, text)), ["file"], "{path}");
    }
}

#[test]
fn a_text_with_nothing_in_it_has_only_roots() {
    for path in ["a.toml", "a.yaml", "a.md", "a.json"] {
        for text in ["", "\n", "\n \n\n"] {
            let listed = listed(path, text);
            assert_eq!(listed[0].kind, "file", "{path} {text:?}");
            assert_eq!(listed[0].text, text, "{path} {text:?}");
            assert!(listed.len() <= 2, "{path} {text:?}: {listed:#?}");
        }
    }
}

#[test]
fn a_text_of_comments_alone_has_only_roots_and_comments() {
    let comments = [
        (
            "a.toml",
            "# a\n\n# b\n",
            vec!["document", "comment", "comment"],
        ),
        (
            "a.yaml",
            "# a\n\n# b\n",
            vec!["stream", "comment", "comment"],
        ),
        (
            "a.json",
            "// a\n\n// b\n",
            vec!["document", "comment", "comment"],
        ),
        (
            "a.md",
            "<!-- a -->\n",
            vec!["document", "section", "html_block"],
        ),
    ];
    for (path, text, expected) in comments {
        assert_eq!(kinds(&listed(path, text))[1..], expected, "{path}");
    }
}

#[test]
fn the_files_of_this_repository_have_nodes_that_end_at_their_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = files_of_the_four_languages(root);
    for name in [
        "README.md",
        "Cargo.toml",
        ".mcp.json",
        ".github/workflows/ci.yml",
    ] {
        assert!(files.contains(&root.join(name)), "{name} in {files:?}");
    }

    for file in files {
        let path = file.strip_prefix(root).unwrap().to_str().unwrap();
        let listed = listed_when_open(path, &fs::read_to_string(&file).unwrap());

        assert!(listed.len() > 1, "{path}");
        let ends_in_white_space = |node: &&Listed| node.text.ends_with(char::is_whitespace);
        assert_eq!(listed[2..].iter().find(ends_in_white_space), None, "{path}");
    }
}

/// Every `.md`, `.toml`, `.json`, `.yml` and `.yaml` file under `folder`, but for those in Git's
/// folder and the build's, and what tools and agents write as they work: none is committed.
fn files_of_the_four_languages(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries
        .flat_map(|entry| match entry.file_type().unwrap() {
            kind if kind.is_dir() && is_of_the_repository(&entry.path()) => {
                files_of_the_four_languages(&entry.path())
            }
            kind if kind.is_file() && is_of_the_four_languages(&entry.path()) => vec![entry.path()],
            _ => Vec::new(),
        })
        .collect()
}

fn is_of_the_repository(folder: &Path) -> bool {
    let left_out = [
        ".git",
        "target",
        ".sorcerer/state",
        ".superpowers",
        ".claude",
    ];
    !left_out.iter().any(|name| folder.ends_with(name))
}

fn is_of_the_four_languages(file: &Path) -> bool {
    let endings = ["md", "toml", "json", "yml", "yaml"];
    file.extension()
        .is_some_and(|ending| endings.iter().any(|known| ending == *known))
}
