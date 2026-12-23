//! The kernel's tree: nodes built from the spans a parser supplies, hashed from the leaves up, and
//! node ids found only in the version they were made in.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::{Node, Parse, Tree, TreeError};
use support::{MONEY_TEST, NEW_TEST, brackets, typescript};

const ONE_LINE: &str = "const total = roundMoney(sum);\n";

/// The eight spans of spec section 5.3 for `const total = roundMoney(sum);`.
fn one_line_spans() -> Vec<(&'static str, Range<usize>)> {
    vec![
        ("program", 0..31),
        ("lexical_declaration", 0..30),
        ("variable_declarator", 6..29),
        ("identifier", 6..11),
        ("call_expression", 14..29),
        ("identifier", 14..24),
        ("arguments", 24..29),
        ("identifier", 25..28),
    ]
}

fn build(text: &str, spans: &[(&str, Range<usize>)]) -> Result<Tree, TreeError> {
    Tree::build(&Text::new(text), spans, Parse::Clean)
}

fn with_inserted(at: usize, inserted: &str) -> String {
    let mut text = MONEY_TEST.to_string();
    text.insert_str(at, inserted);
    text
}

#[test]
fn eight_spans_make_nine_nodes() {
    let tree = build(ONE_LINE, &one_line_spans()).unwrap();

    assert_eq!(tree.nodes().len(), 9);
    assert_eq!(tree.kind(0), "file");
    assert_eq!(tree.nodes()[0].range, 0..31);
    assert_eq!(tree.nodes()[0].parent, None);
    assert_eq!(tree.nodes()[0].end, 9);
    assert_eq!(tree.kind(1), "program");
    assert_eq!(tree.nodes()[1].parent, Some(0));
    assert_eq!(tree.nodes()[2].parent, Some(1));
    assert_eq!(tree.kind(5), "call_expression");
    assert_eq!(tree.nodes()[5].range, 14..29);
    assert_eq!(tree.nodes()[5].parent, Some(3));
    assert_eq!(tree.nodes()[5].end, 9);
    assert_eq!(tree.nodes()[4].end, 5);
    assert_eq!(tree.parse(), Parse::Clean);
    assert_eq!(tree.version(), Text::new(ONE_LINE).version());
}

#[test]
fn spans_that_overlap_are_refused() {
    let overlapping = [("identifier", 6..11), ("call_expression", 10..29)];
    let outside = [("program", 0..40)];
    let euro = "it(\"€\")";
    let inside_the_euro = [("string", 5..8)];
    let backwards = [("identifier", Range { start: 11, end: 6 })];

    assert_eq!(
        build(ONE_LINE, &overlapping).map(|_| ()),
        Err(TreeError::NotNested { span: 1 })
    );
    assert_eq!(
        build(ONE_LINE, &outside).map(|_| ()),
        Err(TreeError::OutsideTheText { span: 0 })
    );
    assert_eq!(
        build(euro, &inside_the_euro).map(|_| ()),
        Err(TreeError::InsideACharacter { span: 0 })
    );
    assert_eq!(
        build(ONE_LINE, &backwards).map(|_| ()),
        Err(TreeError::Backwards { span: 0 })
    );
}

#[test]
fn a_child_that_starts_before_its_parent_is_refused() {
    let starts_too_early = [("call_expression", 14..29), ("identifier", 10..20)];

    assert_eq!(
        build(ONE_LINE, &starts_too_early).map(|_| ()),
        Err(TreeError::NotNested { span: 1 })
    );
}

#[test]
fn a_later_sibling_that_starts_too_early_is_refused() {
    let out_of_order = [("identifier", 14..24), ("identifier", 6..11)];

    assert_eq!(
        build(ONE_LINE, &out_of_order).map(|_| ()),
        Err(TreeError::NotNested { span: 1 })
    );
}

#[test]
fn an_empty_span_is_left_out() {
    let mut spans = one_line_spans();
    spans.push(("missing", 29..29));

    let with_empty = build(ONE_LINE, &spans).unwrap();
    let without = build(ONE_LINE, &one_line_spans()).unwrap();

    assert_eq!(with_empty.nodes(), without.nodes());
    assert_eq!(with_empty.nodes().len(), 9);
}

#[test]
fn the_example_file_has_62_nodes() {
    let tree = typescript(MONEY_TEST);
    let table = [
        (0, "file", 0..233),
        (10, "call_expression", 39..231),
        (13, "string", 48..60),
        (18, "expression_statement", 72..148),
        (19, "call_expression", 72..147),
        (38, "arguments", 135..141),
        (40, "expression_statement", 152..228),
        (41, "call_expression", 152..227),
        (49, "expression_statement", 188..222),
        (58, "number", 206..209),
        (61, "number", 217..220),
    ];

    assert_eq!(tree.nodes().len(), 62);
    assert_eq!(tree.parse(), Parse::Clean);
    for (position, kind, range) in table {
        assert_eq!(
            (tree.kind(position), &tree.nodes()[position as usize].range),
            (kind, &range),
            "position {position}"
        );
    }
}

#[test]
fn equal_kind_and_bytes_hash_equal() {
    let tree = typescript(MONEY_TEST);
    let hash = |position: usize| tree.nodes()[position].hash;

    assert_eq!(hash(58), hash(61));
    assert_eq!(tree.kind(6), "identifier");
    assert_eq!(tree.kind(13), "string");
    assert_ne!(hash(6), hash(13));
    assert_ne!(
        typescript("toBe(4.2)").nodes()[0].hash,
        typescript("toBe( 4.2 )").nodes()[0].hash
    );
}

#[test]
fn the_same_bytes_of_another_kind_hash_differently() {
    let as_call = brackets("(call (name))");
    let as_name = brackets("(name (name))");

    assert_ne!(as_call.nodes()[1].hash, as_name.nodes()[1].hash);
    assert_eq!(as_call.nodes()[2].hash, as_name.nodes()[2].hash);
}

#[test]
fn an_id_is_found_only_in_its_own_version() {
    let a = typescript(MONEY_TEST);
    let b = typescript(&with_inserted(150, NEW_TEST));
    let second_test = a.id(41);
    let at_another_position = NodeId {
        position: 38,
        ..second_test
    };
    let after_a_grammar_update = NodeId {
        hash: a.nodes()[40].hash,
        ..second_test
    };

    assert_eq!(second_test.version, a.version());
    assert_eq!(second_test.position, 41);
    assert_eq!(second_test.hash, a.nodes()[41].hash);
    assert_eq!(a.find(&second_test), Some(41));
    assert_eq!(b.find(&second_test), None);
    assert_eq!(
        b.find(&NodeId {
            position: 63,
            ..second_test
        }),
        None
    );
    assert_eq!(b.id(63).hash, second_test.hash);
    assert_eq!(a.find(&at_another_position), None);
    assert_eq!(after_a_grammar_update.position, 41);
    assert_eq!(after_a_grammar_update.version, a.version());
    assert_eq!(a.find(&after_a_grammar_update), None);
    assert_eq!(
        a.find(&NodeId {
            position: 62,
            ..second_test
        }),
        None
    );
}

#[test]
fn an_empty_file_is_the_file_node_alone() {
    let tree = build("", &[]).unwrap();

    assert_eq!(
        tree.nodes(),
        &[Node {
            range: 0..0,
            parent: None,
            end: 1,
            hash: tree.nodes()[0].hash,
        }]
    );
    assert_eq!(tree.kind(0), "file");
    assert_eq!(tree.find(&tree.id(0)), Some(0));
    assert_eq!(typescript("").nodes().len(), 1);
}

#[test]
fn a_broken_file_says_so() {
    let broken = with_inserted(150, "  it(\"rounds half down\", () => {\n");

    assert_eq!(typescript(&broken).parse(), Parse::Broken);
}

#[test]
fn brackets_makes_five_nodes() {
    let tree = brackets("(call (name) (args (name)))");
    let kinds: Vec<&str> = (0..5).map(|position| tree.kind(position)).collect();
    let ranges: Vec<Range<usize>> = tree.nodes().iter().map(|node| node.range.clone()).collect();

    assert_eq!(kinds, ["file", "call", "name", "args", "name"]);
    assert_eq!(ranges, [0..27, 0..27, 6..12, 13..26, 19..25]);
    assert_eq!(tree.nodes()[4].parent, Some(3));
    assert_eq!(tree.parse(), Parse::Clean);
}
