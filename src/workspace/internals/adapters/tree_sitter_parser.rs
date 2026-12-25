//! The tree-sitter parser adapter: the parser port of the workspace feature, as the running core
//! and the tests use it.

use std::ops::Range;

use tree_sitter::TreeCursor;

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::ports::parser::{Parsed, Parser};

/// The parser built on tree-sitter: the Rust grammar for a path ending `.rs`, and no spans for
/// any other path. It keeps named nodes only, the grammar's root `source_file` among them, so
/// `fn a() {}` gives `source_file`, `function_item`, `identifier`, `parameters` and `block`.
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug, Default)]
pub struct TreeSitterParser;

impl Parser for TreeSitterParser {
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed {
        if !is_rust(file) {
            return Parsed {
                spans: Vec::new(),
                parse: Parse::Clean,
            };
        }
        parse_rust(&text.to_string())
    }

    fn line_facts(&self, file: &FilePath) -> LineFacts {
        if is_rust(file) {
            RUST_LINE_FACTS
        } else {
            LineFacts::default()
        }
    }
}

/// An inner attribute, `#![allow(dead_code)]`, is of the kind `inner_attribute_item`, so it leads
/// nothing; an inner doc comment is of the same kind as any other comment, so only its start
/// tells it apart.
const RUST_LINE_FACTS: LineFacts = LineFacts {
    leading_kinds: &["attribute_item", "line_comment", "block_comment"],
    inner_comment_starts: &["//!", "/*!"],
    trailing_kinds: &["line_comment", "block_comment"],
    doc_comment_starts: &["///", "/**", "//!", "/*!"],
    separator: Some(','),
};

fn is_rust(file: &FilePath) -> bool {
    file.as_str().ends_with(".rs")
}

/// The named nodes of a Rust text in pre-order, and whether it parsed without an error. A
/// tree-sitter parser cannot be shared between threads, so each call makes its own.
fn parse_rust(source: &str) -> Parsed {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("the Rust grammar fits the tree-sitter version it was built for");
    let parsed = parser
        .parse(source, None)
        .expect("a parse with no time limit and no cancelling always ends with a tree");
    let root = parsed.root_node();
    Parsed {
        spans: named_nodes_in_pre_order(root.walk()),
        parse: if root.has_error() {
            Parse::Broken
        } else {
            Parse::Clean
        },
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
