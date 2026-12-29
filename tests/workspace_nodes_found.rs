//! The `marked_file` and `nodes_of_whole_lines` queries of `workspace` (§5.2 and §5.4 of the pieces
//! design): where the nodes of a document's blocks are now, and which nodes a person may add.

mod support;

use std::fs;
use std::ops::Range;
use std::path::Path;

use sorcerer_ide::kernel::hash::Version;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{ParsesCounted, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::marked_file::marked_file;
use sorcerer_ide::workspace::queries::nodes_of_whole_lines::nodes_of_whole_lines;
use sorcerer_ide::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use sorcerer_ide::workspace::{
    Author, EdgesKept, FilePath, LastChange, MarkedFile, NodeFound, NodeLine, NodeMark, NodeSought,
    NodesFound, Rank, Refusal, TextEdit, TimeOfTheVersion, WholeLines,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, VERSION_A, files_of_the_four_languages, held, path_in_the_repository};

const FN_NOW: &str = "fn now(&self) -> SystemTime {";

/// The bytes of the block of `now` in version A, and where it ends.
const NOW: Range<usize> = 986..1044;
const END_OF_NOW: usize = 1044;

/// Where line 36, the body of `now`, starts.
const BODY_OF_NOW: usize = 1020;

/// The example of the design: a function typed below `now`.
const LATER: &str = "\n    fn later(&self) {}\n";

/// Two functions that are alike in kind, first line and text, with another above them.
const TWO_ALIKE: &str = "fn above() {}\n\nfn same() {}\n\nfn same() {}\n";
const THREE_ALIKE: &str = "fn same() {}\n\nfn same() {}\n\nfn same() {}\n";

/// A workspace that has one file open.
struct Desk {
    workspace: Workspace,
    disk: TestDisk,
    parses: ParsesCounted,
    path: FilePath,
}

impl Desk {
    fn version_a() -> Desk {
        Desk::with(A_PATH, VERSION_A)
    }

    fn rust(text: &str) -> Desk {
        Desk::with("src/small.rs", text)
    }

    fn with(path: &str, text: &str) -> Desk {
        let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
        disk.write(path, text);
        let desk = Desk {
            workspace,
            disk,
            parses,
            path: FilePath::new(path).unwrap(),
        };
        desk.open_the_file();
        desk
    }

    fn open_the_file(&self) {
        let request = WholeLinesRequest {
            file: self.path.clone(),
            node: held(self.nodes().remove(0).id),
        };
        open_lines(&self.workspace, &request).unwrap();
    }

    fn nodes(&self) -> Vec<NodeLine> {
        let every_node = NodesRequest {
            file: self.path.clone(),
            kind: None,
            lines: None,
        };
        nodes(&self.workspace, &every_node).unwrap()
    }

    /// The mark of the outermost node whose first line is `first_line`, the `nth` of those of its kind,
    /// from 1.
    fn mark_of(&self, nth: usize, first_line: &str) -> NodeMark {
        let nodes = self.nodes();
        let is_a_root = |node: &NodeLine| ["file", "source_file"].contains(&node.kind.as_str());
        let begins_so = |node: &&NodeLine| node.first_line == first_line && !is_a_root(node);
        let kind = &nodes.iter().find(begins_so).unwrap().kind;
        let mut alike = nodes
            .iter()
            .filter(begins_so)
            .filter(|node| node.kind == *kind);
        let request = WholeLinesRequest {
            file: self.path.clone(),
            node: held(alike.nth(nth - 1).unwrap().id),
        };
        whole_lines(&self.workspace, &request).unwrap().mark
    }

    /// The person types `text` at byte `at` of the file as it is now.
    fn type_at(&self, at: usize, text: &str) {
        self.type_in(at..at, text);
    }

    /// The person puts `text` in place of `range` of the file as it is now.
    fn type_in(&self, range: Range<usize>, text: &str) {
        let now = file_text(&self.workspace, &self.path).unwrap();
        let edit = TextEdit {
            file: self.path.clone(),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            range,
            time: TimeOfTheVersion::Latest,
            text: text.to_string(),
        };
        let request = EditTextRequest {
            edits: vec![edit],
            author: Author::Person,
        };
        edit_text(&self.workspace, &request).unwrap();
    }

    fn type_and_settle(&self, at: usize, text: &str) {
        self.type_at(at, text);
        let settled = settle(&self.workspace, &self.path).unwrap();
        assert_eq!(settled, Settled::Recorded);
    }

    /// Blocks measured in the text of the file as it is now.
    fn blocks(&self, sought: Vec<NodeSought>) -> Blocks {
        let now = file_text(&self.workspace, &self.path).unwrap();
        Blocks {
            version: now.version,
            last_change: now.last_change,
            sought,
        }
    }

    fn marked(&self) -> MarkedFile {
        marked_file(&self.workspace, &self.path).unwrap()
    }

    fn found(&self, sought: Vec<NodeSought>) -> Vec<NodeFound> {
        match self.blocks(sought).found_in(&self.marked()) {
            NodesFound::Found(found) => found,
            NodesFound::NotNow => panic!("the text is the one asked of, and it is settled"),
        }
    }

    fn find(&self, sought: NodeSought) -> NodeFound {
        self.found(vec![sought]).remove(0)
    }

    /// The node found in a block whose edges are trusted, which is not divided.
    fn here(&self, sought: NodeSought) -> WholeLines {
        match self.find(sought) {
            NodeFound::Here(lines) => lines,
            other => panic!("not found whole: {other:?}"),
        }
    }

    /// The parts of a block that is divided, and which of them is its own.
    fn divided(&self, sought: NodeSought) -> (Vec<WholeLines>, usize) {
        match self.find(sought) {
            NodeFound::Divided { parts, own } => (parts, own),
            other => panic!("not divided: {other:?}"),
        }
    }
}

/// What is sought, and the text that the blocks are measured in.
struct Blocks {
    version: Version,
    last_change: LastChange,
    sought: Vec<NodeSought>,
}

impl Blocks {
    fn found_in(&self, file: &MarkedFile) -> NodesFound {
        file.nodes_found(self.version, self.last_change, &self.sought)
    }
}

fn within(mark: NodeMark, bytes: Range<usize>) -> NodeSought {
    NodeSought {
        mark,
        whole_file: false,
        edges: EdgesKept::Trusted(bytes),
    }
}

fn anywhere(mark: NodeMark) -> NodeSought {
    NodeSought {
        mark,
        whole_file: false,
        edges: EdgesKept::Unknown,
    }
}

fn bytes_of(parts: &[WholeLines]) -> Vec<Range<usize>> {
    parts.iter().map(|part| part.bytes.clone()).collect()
}

fn first_lines_of(parts: &[WholeLines]) -> Vec<&str> {
    let first_lines = parts.iter().map(|part| part.mark.first_line.as_str());
    first_lines.collect()
}

#[test]
fn the_mark_of_now() {
    let desk = Desk::version_a();

    let mark = desk.mark_of(1, FN_NOW);

    assert_eq!(mark.kind, "function_item");
    assert_eq!(mark.first_line, FN_NOW);
    assert!(mark.hash.to_string().starts_with("76887934"));
    let first = Rank {
        of_the_hash: 1,
        of_the_label: 1,
    };
    assert_eq!(mark.rank, first);
}

#[test]
fn a_rank_is_counted_among_the_hash_and_among_the_label() {
    let desk = Desk::rust(
        "fn a() {\n    one();\n}\n\nfn a() {\n    two();\n}\n\nfn a() {\n    one();\n}\n",
    );

    let third = desk.mark_of(3, "fn a() {");

    let rank = Rank {
        of_the_hash: 2,
        of_the_label: 3,
    };
    assert_eq!(third.rank, rank);
}

#[test]
fn a_node_is_found_by_its_hash_where_it_moved() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(0, "// moved\n\n");

    let found = desk.here(anywhere(mark.clone()));

    assert_eq!(found.bytes, 996..1054);
    assert_eq!(found.lines, (37, 39));
    assert_eq!(found.mark, mark);
    assert!(!found.whole_file);
}

#[test]
fn a_node_is_found_by_its_first_line_when_its_body_changed() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(BODY_OF_NOW, "        let _ = 1;\n");

    let found = desk.here(anywhere(mark.clone()));

    assert_eq!(found.lines, (35, 38));
    assert_eq!(found.mark.first_line, FN_NOW);
    assert_ne!(found.mark.hash, mark.hash);
}

#[test]
fn a_node_found_anywhere_has_its_lead() {
    let text = "/// About a.\nfn a() {}\n";
    let mark = Desk::rust(text).mark_of(1, "fn a() {}");
    let desk = Desk::rust(&format!("fn b() {{}}\n\n{text}"));

    let found = desk.here(anywhere(mark));

    assert_eq!(found.lines, (3, 4));
}

#[test]
fn the_second_of_two_alike_is_found_second() {
    let second = Desk::rust(&THREE_ALIKE[..27]).mark_of(2, "fn same() {}");
    let desk = Desk::rust(TWO_ALIKE);

    let found = desk.here(anywhere(second));

    assert_eq!(found.lines, (5, 5));
}

#[test]
fn a_node_is_nowhere_when_two_of_three_are_left_and_it_was_third() {
    let third = Desk::rust(THREE_ALIKE).mark_of(3, "fn same() {}");
    let desk = Desk::rust(TWO_ALIKE);

    assert_eq!(desk.find(anywhere(third)), NodeFound::Nowhere);
}

#[test]
fn the_only_one_left_is_it_whatever_its_rank() {
    let third = Desk::rust(THREE_ALIKE).mark_of(3, "fn same() {}");
    let desk = Desk::rust("fn same() {}\n");

    assert_eq!(desk.here(anywhere(third)).lines, (1, 1));
}

#[test]
fn a_node_that_is_like_none_is_nowhere() {
    let mark = Desk::version_a().mark_of(1, FN_NOW);
    let desk = Desk::rust(TWO_ALIKE);

    assert_eq!(desk.find(anywhere(mark)), NodeFound::Nowhere);
}

#[test]
fn trusted_edges_keep_a_blank_line() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(END_OF_NOW, "\n");

    let found = desk.here(within(mark.clone(), 986..1045));

    assert_eq!(found.bytes, 986..1045);
    assert_eq!(found.lines, (35, 38));
    assert_eq!(found.mark, mark);
}

#[test]
fn later_divides_the_block() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(END_OF_NOW, LATER);

    let (parts, own) = desk.divided(within(mark.clone(), 986..1068));

    assert_eq!(bytes_of(&parts), [986..1045, 1045..1068]);
    assert_eq!(parts[0].lines, (35, 38));
    assert_eq!(parts[1].lines, (39, 39));
    assert_eq!(first_lines_of(&parts), [FN_NOW, "fn later(&self) {}"]);
    assert_eq!(own, 0);
    assert_eq!(parts[0].mark, mark);
}

#[test]
fn later_typed_above_divides_the_block_too() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(NOW.start, "    fn later(&self) {}\n\n");

    let (parts, own) = desk.divided(within(mark, 986..1068));

    assert_eq!(bytes_of(&parts), [986..1010, 1010..1068]);
    assert_eq!(first_lines_of(&parts), ["fn later(&self) {}", FN_NOW]);
    assert_eq!(own, 1);
}

/// The hash comes first, then the first line, then the kind, and with none of them the first part.
#[test]
fn the_blocks_own_part_is_the_one_most_like_it() {
    let text = "struct A;\n\nfn b() {}\n\nfn a() {\n    one();\n}\n";
    let desk = Desk::rust(text);
    let own_of = |mark: NodeMark| desk.divided(within(mark, 0..text.len())).1;
    let mark_in = |text: &str, first_line: &str| Desk::rust(text).mark_of(1, first_line);

    assert_eq!(own_of(desk.mark_of(1, "fn b() {}")), 1);
    assert_eq!(own_of(mark_in("fn a() {\n    two();\n}\n", "fn a() {")), 2);
    assert_eq!(own_of(mark_in("fn c() {}\n", "fn c() {}")), 1);
    assert_eq!(own_of(mark_in("enum E {}\n", "enum E {}")), 0);
}

#[test]
fn a_statement_typed_inside_now_divides_nothing() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(BODY_OF_NOW, "        let _ = 1;\n");

    let found = desk.here(within(mark.clone(), 986..1063));

    assert_eq!(found.bytes, 986..1063);
    assert_eq!(found.lines, (35, 38));
    assert_eq!(found.mark.first_line, FN_NOW);
    assert_ne!(found.mark.hash, mark.hash);
}

/// The comment is outside the block, as somebody else put it there, and the block is still all of
/// `now`: its statements are no nodes to divide it into.
#[test]
fn a_doc_comment_put_above_the_block_leaves_it_whole() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(NOW.start, "    /// The time.\n");

    let found = desk.here(within(mark.clone(), 1004..1062));

    assert_eq!(found.bytes, 1004..1062);
    assert_eq!(found.lines, (36, 38));
    assert_eq!(found.mark, mark);
}

#[test]
fn a_comment_with_its_function_is_one_part() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(END_OF_NOW, "\n    // later\n    fn later(&self) {}\n");

    let (parts, own) = desk.divided(within(mark, 986..1081));

    assert_eq!(bytes_of(&parts), [986..1045, 1045..1081]);
    assert_eq!(parts[1].lines, (39, 40));
    assert_eq!(parts[1].mark.first_line, "fn later(&self) {}");
    assert_eq!(own, 0);
}

/// `Debug,` has its line to itself inside the attribute, and is no part of the block.
#[test]
fn an_attribute_of_several_lines_divides_nothing() {
    let text = "#[derive(\n    Debug,\n    Clone,\n)]\nstruct A;\n";
    let desk = Desk::rust(text);
    let mark = desk.mark_of(1, "struct A;");

    let found = desk.here(within(mark.clone(), 0..text.len()));

    assert_eq!(found.lines, (1, 5));
    assert_eq!(found.mark, mark);
}

/// Somebody who writes the comment first, and then the function, has not begun a block with it.
#[test]
fn comments_that_lead_nothing_stay_with_the_part_above() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(END_OF_NOW, "\n    // one\n    // two\n");

    let found = desk.here(within(mark.clone(), 986..1067));

    assert_eq!(found.bytes, 986..1067);
    assert_eq!(found.lines, (35, 40));
    assert_eq!(found.mark, mark);
}

#[test]
fn comments_are_one_part_with_the_function_typed_below_them() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let typed = "\n    // one\n    // two\n    fn later(&self) {}\n";
    desk.type_and_settle(END_OF_NOW, typed);

    let (parts, own) = desk.divided(within(mark, 986..1090));

    assert_eq!(bytes_of(&parts), [986..1045, 1045..1090]);
    assert_eq!(parts[1].lines, (39, 41));
    assert_eq!(first_lines_of(&parts), [FN_NOW, "fn later(&self) {}"]);
    assert_eq!(own, 0);
}

#[test]
fn a_comment_with_a_blank_line_below_it_stays_with_the_part_above() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_and_settle(END_OF_NOW, "\n    // one\n\n    fn later(&self) {}\n");

    let (parts, own) = desk.divided(within(mark, 986..1080));

    assert_eq!(bytes_of(&parts), [986..1057, 1057..1080]);
    assert_eq!(first_lines_of(&parts), [FN_NOW, "fn later(&self) {}"]);
    assert_eq!(own, 0);
}

#[test]
fn a_comment_above_every_part_is_in_the_first() {
    let text = "// one\n\nfn a() {}\n\nfn b() {}\n";
    let desk = Desk::rust(text);
    let mark = desk.mark_of(1, "fn b() {}");

    let (parts, own) = desk.divided(within(mark, 0..text.len()));

    assert_eq!(bytes_of(&parts), [0..19, 19..29]);
    assert_eq!(own, 1);
}

#[test]
fn a_block_of_comments_that_lead_nothing_takes_the_mark_of_the_first() {
    let text = "// one\n// two\n";
    let desk = Desk::rust(text);
    let mark = desk.mark_of(1, "// two");

    let found = desk.here(within(mark, 0..text.len()));

    assert_eq!(found.lines, (1, 2));
    assert_eq!(found.mark, desk.mark_of(1, "// one"));
}

/// An inner attribute leads nothing, whatever stands below it.
#[test]
fn an_inner_attribute_stays_with_the_part_above() {
    let text = "fn a() {}\n\n#![allow(dead_code)]\nfn b() {}\n";
    let desk = Desk::rust(text);
    let mark = desk.mark_of(1, "fn a() {}");

    let one = desk.here(within(mark.clone(), 0..32));
    let (parts, own) = desk.divided(within(mark.clone(), 0..text.len()));

    assert_eq!(one.mark, mark);
    assert_eq!(bytes_of(&parts), [0..32, 32..42]);
    assert_eq!(own, 0);
}

/// Neither function has its lines to itself, so the block cannot be parted between them. It is not
/// parted into the statements of `now` either.
#[test]
fn a_function_typed_on_the_line_of_the_closing_bracket_divides_nothing_until_the_line_is_broken() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let after_the_bracket = END_OF_NOW - 1;

    desk.type_and_settle(after_the_bracket, " fn later(&self) {}");
    let on_one_line = desk.here(within(mark.clone(), 986..1063));
    desk.type_in(after_the_bracket..after_the_bracket + 1, "\n    ");
    settle(&desk.workspace, &desk.path).unwrap();
    let (parts, own) = desk.divided(within(mark.clone(), 986..1067));

    assert_eq!(on_one_line.bytes, 986..1063);
    assert_eq!(on_one_line.mark, mark);
    assert_eq!(bytes_of(&parts), [986..1044, 1044..1067]);
    assert_eq!(first_lines_of(&parts), [FN_NOW, "fn later(&self) {}"]);
    assert_eq!(own, 0);
}

/// A line end that is deleted joins two lines, and the edge between two blocks is then inside a line. The
/// block above ends there and the one below begins there. Neither is divided into the statements of its
/// function, all of whose bytes it still has.
#[test]
fn a_function_whose_line_goes_on_past_the_block_is_not_divided_into_its_statements() {
    let two_calls = "() {\n    x();\n    y();\n}\n";
    let above = format!("fn a{two_calls}\nfn b() {{}}\n");
    let below = format!("fn z() {{}}\nfn a{two_calls}");
    // The text, the line end that goes, and the bytes of the block of `a` after that.
    let cases = [(above, 28..29, 0..28), (below, 9..10, 9..38)];
    for (text, line_end, block) in cases {
        let desk = Desk::rust(&text);
        let mark = desk.mark_of(1, "fn a() {");

        desk.type_in(line_end, "");
        settle(&desk.workspace, &desk.path).unwrap();
        let found = desk.here(within(mark.clone(), block.clone()));

        assert_eq!(found.bytes, block);
        assert_eq!(found.mark, mark);
    }
}

/// The key `t2` shares its line only with its own table, which goes on below the block. The pair above
/// it is still the block's one node, and an edit of the pair gives the block a new mark.
#[test]
fn a_table_header_typed_in_the_block_of_a_pair_leaves_it_the_mark_of_the_pair() {
    let desk = Desk::with("small.toml", "[t]\nc = 3\nd = 4\n");
    let mark = desk.mark_of(1, "c = 3");

    desk.type_and_settle(10, "[t2]\n");
    desk.type_and_settle(9, "0");
    let found = desk.here(within(mark, 4..16));

    assert_eq!(found.bytes, 4..16);
    assert_eq!(found.mark, desk.mark_of(1, "c = 30"));
}

#[test]
fn a_yaml_key_typed_above_the_pairs_below_leaves_the_block_the_mark_of_its_pair() {
    let desk = Desk::with("small.yml", "t:\n  c: 3\n  d: 4\n");
    let mark = desk.mark_of(1, "c: 3");

    desk.type_and_settle(10, "t2:\n");
    desk.type_and_settle(9, "0");
    let found = desk.here(within(mark, 3..15));

    assert_eq!(found.bytes, 3..15);
    assert_eq!(found.mark, desk.mark_of(1, "c: 30"));
}

/// The `y` of the statement that goes on below the block does not keep the two calls together.
#[test]
fn a_statement_that_goes_on_below_the_block_does_not_keep_it_whole() {
    let desk = Desk::rust("fn f() {\n    a();\n    b();\n    c();\n}\n");
    let mark = desk.mark_of(1, "a();");

    desk.type_and_settle(27, "    let y =\n");
    let (parts, own) = desk.divided(within(mark, 9..39));

    assert_eq!(bytes_of(&parts), [9..18, 18..39]);
    assert_eq!(first_lines_of(&parts), ["a();", "b();"]);
    assert_eq!(own, 0);
}

/// The line `[t2] # why` belongs to the table that goes on below, whatever stands on it.
#[test]
fn a_table_header_with_a_comment_leaves_the_block_the_mark_of_the_pair() {
    let desk = Desk::with("small.toml", "[t]\nc = 3\nd = 4\n");
    let mark = desk.mark_of(1, "c = 3");

    desk.type_and_settle(10, "[t2] # why\n");
    desk.type_and_settle(9, "0");
    let found = desk.here(within(mark, 4..22));

    assert_eq!(found.bytes, 4..22);
    assert_eq!(found.mark, desk.mark_of(1, "c = 30"));
}

#[test]
fn a_statement_with_a_type_that_goes_on_below_leaves_the_block_the_mark_of_the_call() {
    let desk = Desk::rust("fn f() {\n    a();\n    c();\n}\n");
    let mark = desk.mark_of(1, "a();");

    desk.type_and_settle(18, "    let y: u8 =\n");
    desk.type_and_settle(13, "a");
    let found = desk.here(within(mark, 9..35));

    assert_eq!(found.bytes, 9..35);
    assert_eq!(found.mark, desk.mark_of(1, "aa();"));
}

#[test]
fn a_function_header_that_goes_on_below_leaves_the_block_the_mark_of_the_call() {
    let desk = Desk::rust("fn f() {\n    a();\n    b();\n}\n");
    let mark = desk.mark_of(1, "a();");

    desk.type_at(27, "    }\n");
    desk.type_and_settle(18, "    fn g(x: u8, y: u8) {\n");
    desk.type_and_settle(13, "a");
    let found = desk.here(within(mark, 9..44));

    assert_eq!(found.bytes, 9..44);
    assert_eq!(found.mark, desk.mark_of(1, "aa();"));
}

/// The price of the rule: `b` and `c` are whole, but they stand on the opening line of a module that
/// goes on below the block. They are passed over, and stay in the block of `a`.
#[test]
fn functions_on_the_opening_line_of_a_module_that_goes_on_below_are_passed_over() {
    let desk = Desk::rust("fn a() {}\nmod m { fn b() {} fn c() {}\n    fn d() {}\n}\n");
    let old = desk.mark_of(1, "fn d() {}");

    let found = desk.here(within(old, 0..38));

    assert_eq!(found.bytes, 0..38);
    assert_eq!(found.mark, desk.mark_of(1, "fn a() {}"));
}

/// The comment leads `a`, which is outside the block. The block takes the comment's new mark all the
/// same, so that it is found by it when nothing is known of its edges.
#[test]
fn a_block_of_a_comment_that_leads_a_node_outside_it_takes_its_new_mark() {
    let desk = Desk::rust("// old\nfn a() {}\n");
    let old = desk.mark_of(1, "// old");
    desk.type_in(3..6, "new");
    settle(&desk.workspace, &desk.path).unwrap();

    let edited = desk.here(within(old, 0..7));
    let again = desk.here(anywhere(edited.mark.clone()));

    assert_eq!(edited.bytes, 0..7);
    assert_eq!(edited.mark.first_line.trim_end(), "// new");
    assert_eq!(again, edited);
}

#[test]
fn a_block_of_several_comments_that_lead_a_node_outside_it_is_not_divided() {
    let desk = Desk::rust("/// one\n#[test]\nfn a() {}\n");
    let mark = desk.mark_of(1, "#[test]");

    let found = desk.here(within(mark, 0..16));

    assert_eq!(found.lines, (1, 2));
    assert_eq!(found.mark.first_line, "/// one");
}

#[test]
fn a_block_with_no_node_in_it_keeps_its_bytes_and_its_mark() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);

    let empty = desk.here(within(mark.clone(), 986..986));

    assert_eq!(empty.bytes, 986..986);
    assert_eq!(empty.lines, (35, 35));
    assert_eq!(empty.mark, mark);
}

#[test]
fn the_whole_file_is_always_here() {
    let desk = Desk::version_a();
    let mark = Desk::rust(TWO_ALIKE).mark_of(1, "fn above() {}");
    let whole = NodeSought {
        whole_file: true,
        ..anywhere(mark)
    };

    let found = desk.here(whole);

    assert_eq!(found.bytes, 0..1046);
    assert_eq!(found.lines, (1, 38));
    assert_eq!(found.mark.kind, "file");
    assert_eq!(found.mark.hash, desk.nodes()[0].id.hash);
    assert!(found.whole_file);
}

#[test]
fn nodes_are_found_in_the_order_they_are_sought() {
    let desk = Desk::version_a();
    let first_line_of_at = "pub fn at(time: SystemTime) -> Self {";
    let sought = [FN_NOW, first_line_of_at].map(|first_line| desk.mark_of(1, first_line));

    let found = desk.found(sought.iter().cloned().map(anywhere).collect());

    let marks = found.into_iter().map(|found| match found {
        NodeFound::Here(lines) => lines.mark,
        other => panic!("not found whole: {other:?}"),
    });
    assert_eq!(marks.collect::<Vec<_>>(), sought);
}

#[test]
fn text_that_waits_to_be_settled_is_not_now() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    desk.type_at(END_OF_NOW, "\n");
    let blocks = desk.blocks(vec![within(mark, 986..1045)]);

    let before = blocks.found_in(&desk.marked());
    settle(&desk.workspace, &desk.path).unwrap();
    let after = blocks.found_in(&desk.marked());

    assert_eq!(before, NodesFound::NotNow);
    assert!(matches!(after, NodesFound::Found(_)));
}

#[test]
fn another_version_is_not_now() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let blocks = desk.blocks(vec![within(mark, NOW)]);
    desk.type_and_settle(END_OF_NOW, "\n");

    assert_eq!(blocks.found_in(&desk.marked()), NodesFound::NotNow);
}

/// Between the marking and the lock of whoever asked, the text moved on and the blocks followed it.
#[test]
fn a_file_marked_before_a_change_is_not_now_for_blocks_after_it() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let marked_in_a = desk.marked();
    let in_a = desk.blocks(vec![within(mark.clone(), NOW)]);
    desk.type_and_settle(END_OF_NOW, "\n");
    let after_it = desk.blocks(vec![within(mark, 986..1045)]);

    assert_eq!(after_it.found_in(&marked_in_a), NodesFound::NotNow);
    assert!(matches!(in_a.found_in(&marked_in_a), NodesFound::Found(_)));
}

/// The text is version A again, but two changes later.
#[test]
fn another_last_change_is_not_now() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let blocks = desk.blocks(vec![within(mark, NOW)]);
    desk.type_and_settle(END_OF_NOW, "\n");
    desk.type_in(END_OF_NOW..END_OF_NOW + 1, "");
    settle(&desk.workspace, &desk.path).unwrap();
    let now = desk.blocks(Vec::new());
    assert_eq!(now.version, blocks.version);
    assert_ne!(now.last_change, blocks.last_change);

    assert_eq!(blocks.found_in(&desk.marked()), NodesFound::NotNow);
}

#[test]
fn it_neither_parses_nor_looks_at_the_disk() {
    let desk = Desk::version_a();
    let mark = desk.mark_of(1, FN_NOW);
    let blocks = desk.blocks(vec![within(mark.clone(), NOW), anywhere(mark)]);
    let (parses, reads) = (desk.parses.so_far(), desk.disk.reads_of(A_PATH));

    let found = blocks.found_in(&desk.marked());

    assert!(matches!(found, NodesFound::Found(_)));
    assert_eq!(desk.parses.so_far(), parses);
    assert_eq!(desk.disk.reads_of(A_PATH), reads);
}

#[test]
fn a_file_closed_to_everyone_is_refused() {
    let desk = Desk::version_a();
    let look = WholeLinesRequest {
        file: desk.path.clone(),
        node: held(desk.nodes()[0].id),
    };
    let refusal = || marked_file(&desk.workspace, &desk.path).unwrap_err();

    desk.disk.delete(A_PATH);
    open_lines(&desk.workspace, &look).unwrap_err();
    let gone = refusal();
    desk.disk.write_bytes(A_PATH, &[0xff]);
    open_lines(&desk.workspace, &look).unwrap_err();
    let not_text = refusal();

    let file = || desk.path.clone();
    assert_eq!(gone, Refusal::NoSuchFile { file: file() });
    assert_eq!(not_text, Refusal::NotUtf8 { file: file() });
}

#[test]
fn a_file_that_was_never_opened_is_refused() {
    let desk = Desk::version_a();
    let file = FilePath::new("src/other.rs").unwrap();
    desk.disk.write("src/other.rs", TWO_ALIKE);

    let refused = marked_file(&desk.workspace, &file).unwrap_err();

    assert_eq!(refused, Refusal::NoSuchFile { file });
}

#[test]
fn a_file_broken_on_the_disk_has_only_its_own_node() {
    let mark = Desk::version_a().mark_of(1, FN_NOW);
    let desk = Desk::with(A_PATH, &VERSION_A.replacen("self.time", "self.time(", 1));
    let whole = NodeSought {
        whole_file: true,
        ..anywhere(mark.clone())
    };

    let found = desk.found(vec![anywhere(mark), whole]);

    assert_eq!(found[0], NodeFound::Nowhere);
    assert!(matches!(&found[1], NodeFound::Here(lines) if lines.lines == (1, 38)));
    let listed = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();
    assert_eq!(listed.nodes.len(), 1);
    assert!(listed.nodes[0].1.whole_file);
}

#[test]
fn the_nodes_of_whole_lines_of_version_a() {
    let desk = Desk::version_a();

    let listed = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();

    let (file, whole) = &listed.nodes[0];
    assert_eq!(file.kind, "file");
    assert_eq!((file.id.position, whole.lines), (0, (1, 38)));
    let (now, lines) = listed
        .nodes
        .iter()
        .find(|(node, _)| node.first_line == FN_NOW)
        .unwrap();
    assert_eq!(now.kind, "function_item");
    assert_eq!((lines.lines, lines.bytes.clone()), ((35, 37), NOW));
    assert_eq!(lines.mark, desk.mark_of(1, FN_NOW));
    let of_line_35 = listed.nodes.iter().filter(|(node, _)| node.lines.0 == 35);
    assert_eq!(of_line_35.count(), 1);
    let positions: Vec<_> = listed
        .nodes
        .iter()
        .map(|(node, _)| node.id.position)
        .collect();
    assert!(positions.is_sorted());
    assert_eq!(listed.last_change, LastChange::NoneYet);
}

#[test]
fn a_file_broken_by_typing_lists_only_its_own_node() {
    let desk = Desk::version_a();
    desk.type_at(1037, "(");

    let listed = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();

    assert_eq!(listed.nodes.len(), 1);
    assert_eq!(listed.nodes[0].1.lines, (1, 38));
    assert_ne!(listed.last_change, LastChange::NoneYet);
}

/// The disk moved under the open file and no command has looked: the list is of the text held.
#[test]
fn a_held_file_is_listed_as_held_and_another_from_the_disk() {
    let desk = Desk::version_a();
    desk.disk.write(A_PATH, "fn other() {}\n");
    let other = FilePath::new("src/other.rs").unwrap();
    desk.disk.write("src/other.rs", TWO_ALIKE);
    let reads = desk.disk.reads_of(A_PATH);

    let held = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();
    let from_the_disk = nodes_of_whole_lines(&desk.workspace, &other).unwrap();

    assert_eq!(held.nodes[0].1.lines, (1, 38));
    assert_eq!(desk.disk.reads_of(A_PATH), reads);
    assert_eq!(from_the_disk.nodes.len(), 4);
    let still_closed = marked_file(&desk.workspace, &other).unwrap_err();
    assert_eq!(still_closed, Refusal::NoSuchFile { file: other });
}

#[test]
fn a_file_that_is_not_there_has_no_list() {
    let desk = Desk::version_a();
    let file = FilePath::new("src/nothing.rs").unwrap();

    let refused = nodes_of_whole_lines(&desk.workspace, &file);

    assert_eq!(refused, Err(Refusal::NoSuchFile { file }));
}

/// In every short Markdown, TOML, JSON and YAML file of this repository, each node listed is found
/// again by its mark, and a block of the whole text is divided into parts that leave no byte out and
/// hold none twice.
#[test]
fn every_node_listed_is_found_again_and_the_parts_cover_the_block() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let small = |file: &&std::path::PathBuf| fs::metadata(file).unwrap().len() < 8_000;
    for file in files_of_the_four_languages(root).iter().filter(small) {
        let text = fs::read_to_string(file).unwrap();
        let desk = Desk::with(&path_in_the_repository(root, file), &text);
        let listed = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();
        let nodes: Vec<WholeLines> = listed.nodes.into_iter().skip(1).map(|(_, it)| it).collect();
        let Some(any) = nodes.first() else {
            continue;
        };

        let again = desk.found(nodes.iter().map(|it| anywhere(it.mark.clone())).collect());
        let expected: Vec<_> = nodes.iter().cloned().map(NodeFound::Here).collect();
        assert_eq!(again, expected, "{}", desk.path);

        let parts = match desk.find(within(any.mark.clone(), 0..text.len())) {
            NodeFound::Here(one) => vec![one],
            NodeFound::Divided { parts, .. } => parts,
            NodeFound::Nowhere => panic!("a block with trusted edges is never lost"),
        };
        let end = parts.iter().fold(0, |end, part| {
            assert_eq!(part.bytes.start, end, "{}", desk.path);
            assert!(!part.bytes.is_empty());
            part.bytes.end
        });
        assert_eq!(end, text.len(), "{}", desk.path);
    }
}

/// In the same files, and in version A, the block of each node listed is whole with trusted edges, and
/// has the mark of a node on those very lines.
#[test]
fn the_block_of_every_node_listed_is_whole() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let small = |file: &std::path::PathBuf| fs::metadata(file).unwrap().len() < 8_000;
    let of_the_repository = files_of_the_four_languages(root).into_iter().filter(small);
    let version_a = (A_PATH.to_string(), VERSION_A.to_string());
    let files = of_the_repository
        .map(|file| {
            let text = fs::read_to_string(&file).unwrap();
            (path_in_the_repository(root, &file), text)
        })
        .chain([version_a]);
    // A mark of none of these files: a block that keeps it was not given one.
    let old = Desk::rust("enum Old {}\n").mark_of(1, "enum Old {}");
    for (path, text) in files {
        let desk = Desk::with(&path, &text);
        let listed = nodes_of_whole_lines(&desk.workspace, &desk.path).unwrap();
        let nodes: Vec<WholeLines> = listed.nodes.into_iter().skip(1).map(|(_, it)| it).collect();
        let blocks = nodes.iter().map(|it| within(old.clone(), it.bytes.clone()));

        let found = desk.found(blocks.collect());

        for (node, found) in nodes.iter().zip(found) {
            let NodeFound::Here(found) = found else {
                panic!("{path}: {node:?} is {found:?}");
            };
            assert_eq!(found.bytes, node.bytes, "{path}");
            assert!(nodes.contains(&found), "{path}: {node:?} is {found:?}");
        }
    }
}
