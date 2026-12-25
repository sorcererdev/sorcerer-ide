//! The tree-sitter parser adapter: the parser port of the workspace feature, as the running core
//! and the tests use it.

use tree_sitter::TreeCursor;

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::ports::parser::{Parsed, Parser};

use super::language::Language;
use super::tidy_spans::{Span, tidied};

/// The parser built on tree-sitter: the grammar of the language a path names, and no spans for a
/// path that names none, such as `LICENSE`. It keeps named nodes only, the grammar's root among
/// them, so the Rust `fn a() {}` gives `source_file`, `function_item`, `identifier`, `parameters`
/// and `block`. The spans of every language but Rust are tidied (see `tidied`).
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug, Default)]
pub struct TreeSitterParser;

impl Parser for TreeSitterParser {
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed {
        match Language::of(file) {
            Some(language) => parse_as(language, &text.to_string()),
            None => Parsed {
                spans: Vec::new(),
                parse: Parse::Clean,
            },
        }
    }

    fn line_facts(&self, file: &FilePath) -> LineFacts {
        Language::of(file).map_or_else(LineFacts::default, Language::line_facts)
    }
}

/// The nodes of a text in pre-order, and whether it parsed without an error. The nodes of a broken
/// parse are guesses, and are given as the grammar has them. A tree-sitter parser cannot be
/// shared between threads, so each call makes its own.
fn parse_as(language: Language, source: &str) -> Parsed {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language.grammar())
        .expect("each grammar fits the tree-sitter version it is built with");
    let parsed = parser
        .parse(source, None)
        .expect("a parse with no time limit and no cancelling always ends with a tree");
    let root = parsed.root_node();
    let spans = named_nodes_in_pre_order(root.walk());
    if root.has_error() {
        return Parsed {
            spans,
            parse: Parse::Broken,
        };
    }
    Parsed {
        spans: tidied(language, source, spans),
        parse: Parse::Clean,
    }
}

fn named_nodes_in_pre_order(mut cursor: TreeCursor<'_>) -> Vec<Span> {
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
