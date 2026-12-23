//! A Rust file's named tree-sitter nodes in pre-order, as the kernel's `Tree::build` wants them.

use std::ops::Range;

use tree_sitter::TreeCursor;

/// A parsed file: the named nodes as (kind, byte range).
pub struct Spans {
    pub spans: Vec<(String, Range<usize>)>,
}

impl Spans {
    /// The spans as `Tree::build` takes them.
    pub fn as_kinds(&self) -> Vec<(&str, Range<usize>)> {
        let spans = self.spans.iter();
        spans
            .map(|(kind, range)| (kind.as_str(), range.clone()))
            .collect()
    }
}

pub fn spans_of(source: &str) -> Spans {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("the Rust grammar loads");
    let parsed = parser
        .parse(source, None)
        .expect("a parse with no time limit");
    let root = parsed.root_node();
    assert!(!root.has_error(), "the file must parse cleanly");
    Spans {
        spans: named_nodes_in_pre_order(root.walk()),
    }
}

fn named_nodes_in_pre_order(mut cursor: TreeCursor<'_>) -> Vec<(String, Range<usize>)> {
    let mut spans = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            spans.push((node.kind().to_string(), node.byte_range()));
        }
        if !move_to_next_in_pre_order(&mut cursor) {
            return spans;
        }
    }
}

/// Moves to the first child, else the next sibling, else the next sibling of the nearest
/// ancestor that has one. False when the walk is over.
fn move_to_next_in_pre_order(cursor: &mut TreeCursor<'_>) -> bool {
    if cursor.goto_first_child() {
        return true;
    }
    loop {
        if cursor.goto_next_sibling() {
            return true;
        }
        if !cursor.goto_parent() {
            return false;
        }
    }
}
