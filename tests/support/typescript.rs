//! Trees from the tree-sitter TypeScript grammar, standing in for the parser a feature will use.

use std::ops::Range;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::{Parse, Tree};
use tree_sitter::TreeCursor;

/// A tree from the tree-sitter TypeScript grammar: its named nodes in pre-order, the grammar's
/// root `program` among them, under the kernel's file node. The parse is broken when the root
/// holds an error. The spec's example file gives 62 nodes.
pub fn typescript(text: &str) -> Tree {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        .expect("the TypeScript grammar loads");
    let parsed = parser
        .parse(text, None)
        .expect("a parse with no time limit");
    let root = parsed.root_node();
    let parse = if root.has_error() {
        Parse::Broken
    } else {
        Parse::Clean
    };
    let spans = named_nodes_in_pre_order(root.walk());
    Tree::build(&Text::new(text), &spans, parse).expect("tree-sitter nodes nest")
}

fn named_nodes_in_pre_order(mut cursor: TreeCursor<'_>) -> Vec<(&str, Range<usize>)> {
    let mut spans = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            spans.push((node.kind(), node.byte_range()));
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
